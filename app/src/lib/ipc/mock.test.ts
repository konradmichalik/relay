import { describe, expect, it } from 'vitest';
import type { RunEvent, SendRequest, StartResult } from './contract';
import { MockIpc } from './mock';
import { MOCK_ROOT } from './mock-data';

const AUTH = `${MOCK_ROOT}/auth.http`;
const CATALOG = `${MOCK_ROOT}/catalog.http`;
const SHELVES = `${MOCK_ROOT}/shelves/shelves.http`;

async function send(ipc: MockIpc, path: string, name: string, environment: string | null = 'local', confirmedProduction = false) {
  const { text } = await ipc.readFile(path);
  const outline = await ipc.outline(path, text);
  const index = outline.requests.find((request) => request.name === name)?.index ?? -1;
  const request: SendRequest = { path, index, text, environment, confirmedProduction };
  const events: RunEvent[] = [];
  let finish: () => void = () => {};
  const finished = new Promise<void>((resolve) => (finish = resolve));
  const result: StartResult = await ipc.send(request, (event) => {
    events.push(event);
    if (event.type === 'runFinished') finish();
  });
  if (result.started) await finished;
  return { result, events, types: events.map((event) => event.type) };
}

describe('mock ipc', () => {
  it('reports a passing request in the core order', async () => {
    const { types, events } = await send(new MockIpc({ stepDelayMs: 0 }), CATALOG, 'List books');
    expect(types).toEqual(['runStarted', 'requestStarted', 'requestPhase', 'requestPhase', 'responseReceived', 'checkResult', 'requestFinished', 'runFinished']);
    expect(events[0]).toMatchObject({ requests: [{ id: 'catalog.http#List books', file: 'catalog.http' }] });
  });

  it('reports a failing check before the result', async () => {
    const { events } = await send(new MockIpc({ stepDelayMs: 0 }), CATALOG, 'Missing book');
    expect(events[5]).toMatchObject({ type: 'checkResult', check: { status: 'failed' } });
    expect(events[6]).toMatchObject({ type: 'requestFinished', result: { response: { status: 404 } } });
  });

  it('finishes a transport error without a response', async () => {
    const { types, events } = await send(new MockIpc({ stepDelayMs: 0 }), SHELVES, 'Unreachable mirror');
    expect(types).toEqual(['runStarted', 'requestStarted', 'requestPhase', 'requestPhase', 'requestFinished', 'runFinished']);
    expect(events[4]).toMatchObject({ result: { error: { kind: 'transport.refused' } } });
  });

  it('refuses writing requests in production until confirmed', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const refused = await send(ipc, SHELVES, 'Create a shelf', 'production');
    expect(refused.result).toEqual({
      started: false,
      error: expect.objectContaining({ kind: 'usage.production_confirmation_required', writingMethods: ['POST'] }),
    });
    expect(refused.events).toEqual([]);
    const confirmed = await send(ipc, SHELVES, 'Create a shelf', 'production', true);
    expect(confirmed.result.started).toBe(true);
  });

  it('names missing variables before sending', async () => {
    const { result, events } = await send(new MockIpc({ stepDelayMs: 0 }), AUTH, 'Log in as a reader', 'production', true);
    expect(result).toMatchObject({ started: false, error: { kind: 'resolve.missing_variable', missingVariables: ['password'] } });
    expect(events).toEqual([]);
  });

  it('keeps globals across sends', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    expect((await send(ipc, AUTH, 'Current account')).result).toMatchObject({ error: { missingVariables: ['token'] } });
    await send(ipc, AUTH, 'Log in as a reader');
    expect((await send(ipc, AUTH, 'Current account')).result.started).toBe(true);
  });

  it('records history oldest first and skips @no-log requests', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    await send(ipc, CATALOG, 'List books');
    await send(ipc, CATALOG, 'List books', 'staging');
    await send(ipc, AUTH, 'Log in as a reader');
    await send(ipc, AUTH, 'Current account');
    const history = await ipc.history('catalog.http#List books');
    expect(history.entries.map((entry) => entry.environment)).toEqual(['local', 'staging']);
    expect((await ipc.history('auth.http#Current account')).entries).toEqual([]);
    expect(ipc.bodyUrl({ historyKey: history.key, entryId: history.entries[1].id })).toMatch(/^data:application\/json/);
  });

  it('builds the relay run command like the backend, every word shell-quoted', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const spaced = await ipc.createFile("my api/it's.http");
    const run = (patch: Partial<Parameters<MockIpc['runCommand']>[0]>) =>
      ipc.runCommand({ paths: [spaced.path], environment: 'my env', confirmedProduction: false, ...patch });

    expect(await run({})).toBe("relay run 'my api/it'\\''s.http' --env 'my env'");
    expect(await run({ paths: [MOCK_ROOT, CATALOG], environment: null, bail: true, confirmedProduction: true })).toBe('relay run . catalog.http --bail --yes');
    expect(await run({ paths: ['/elsewhere/a b.http'], environment: null })).toBe("relay run '/elsewhere/a b.http'");

    const admin = `${MOCK_ROOT}/admin.http`;
    expect(await run({ paths: [admin], environment: 'local' })).toBe('relay run admin.http --env local');
    await ipc.setTrust(true);
    expect(await run({ paths: [admin], environment: 'local' })).toBe('relay run admin.http --env local --allow-env API_TOKEN --allow-outside-workspace');
  });

  it('detects a save conflict against the base hash', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const opened = await ipc.readFile(CATALOG);
    ipc.simulateExternalWrite(CATALOG, 'GET http://other\n');
    expect(await ipc.externalChange(opened.hash, true, CATALOG)).toBe('conflict');
    expect(await ipc.saveFile(CATALOG, 'GET http://mine\n', opened.hash)).toMatchObject({ saved: false, diskText: 'GET http://other\n' });
  });

  it('outlines a REST Client file with its dialect and hint diagnostics', async () => {
    const ipc = new MockIpc();
    const path = `${MOCK_ROOT}/imported/rest-client.http`;
    const { text } = await ipc.readFile(path);
    const outline = await ipc.outline(path, text);
    expect(outline.dialect).toBe('restClient');
    expect(outline.diagnostics.map((d) => [d.kind, d.severity])).toEqual([
      ['dialect.rest_client.note', 'hint'],
      ['dialect.rest_client.request_variable', 'hint'],
      ['dialect.rest_client.guid', 'hint'],
    ]);
    const guid = outline.diagnostics[2];
    expect(new TextDecoder().decode(new TextEncoder().encode(text).slice(guid.span.start, guid.span.end))).toBe('{{$guid}}');
    expect((await ipc.outline(AUTH, (await ipc.readFile(AUTH)).text)).dialect).toBe('jetBrains');
  });
});

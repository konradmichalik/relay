import { describe, expect, it } from 'vitest';
import type { RunEvent, WorkspaceEvent } from './contract';
import { MockIpc } from './mock';
import { MOCK_ROOT } from './mock-data';

const ADMIN = `${MOCK_ROOT}/admin.http`;
const SHELVES = `${MOCK_ROOT}/shelves/shelves.http`;

async function indexOf(ipc: MockIpc, path: string, text: string, name: string): Promise<number> {
  return (await ipc.outline(path, text)).requests.find((request) => request.name === name)?.index ?? -1;
}

async function explain(ipc: MockIpc, path: string, needle: string, environment: string | null = 'local') {
  const { text } = await ipc.readFile(path);
  return ipc.explainVariable({ path, text, offset: text.indexOf(needle) + 2, environment });
}

describe('mock ipc, wave 3', () => {
  it('explains a private value that overrides the public one', async () => {
    const info = await explain(new MockIpc({ stepDelayMs: 0 }), ADMIN, '{{host}}');
    expect(info).toEqual({
      name: 'host',
      value: '***',
      masked: true,
      source: { kind: 'privateEnv', file: 'http-client.private.env.json', environment: 'local', line: null },
      overrides: [{ kind: 'publicEnv', file: 'http-client.env.json', environment: 'local', line: null }],
      blockedByTrust: false,
    });
    expect(await explain(new MockIpc(), ADMIN, '{{host}}', 'staging')).toMatchObject({ value: 'https://staging.bookshelf.example', masked: false, overrides: [] });
  });

  it('lists the variables of the environment like explanations, private values masked', async () => {
    const ipc = new MockIpc();
    const listed = await ipc.listVariables({ path: null, environment: 'local' });
    expect(listed.map((info) => [info.name, info.value, info.source?.kind])).toEqual([
      ['host', '***', 'privateEnv'],
      ['password', '***', 'privateEnv'],
    ]);
    expect(await ipc.listVariables({ path: ADMIN, environment: 'production' })).toMatchObject([{ name: 'host', value: 'https://bookshelf.example' }]);
    expect(await ipc.listVariables({ path: null, environment: null })).toEqual([]);
  });

  it('explains inline, dynamic and missing variables and nothing outside braces', async () => {
    const ipc = new MockIpc();
    const text = '@id = 7\nGET {{host}}/{{id}}/{{$uuid}}/{{nope}}\n';
    const at = (needle: string, delta = 2) => ipc.explainVariable({ path: `${MOCK_ROOT}/x.http`, text, offset: text.indexOf(needle) + delta, environment: 'local' });
    expect(await at('{{id}}')).toMatchObject({ value: '7', source: { kind: 'inline', file: 'x.http', line: 1 } });
    expect(await at('{{$uuid}}')).toMatchObject({ value: null, source: { kind: 'dynamic' } });
    expect(await at('{{nope}}')).toMatchObject({ value: null, source: null });
    expect(await at('GET', 0)).toBeNull();
  });

  it('names what the block\'s pre-request handler sets without running it', async () => {
    const ipc = new MockIpc();
    const text = [
      '@id = 7',
      '< {%',
      "  request.variables.set('sig', 'x');",
      "  client.global.set('host', 'y');",
      "  client.global.set('id', 'z');",
      '%}',
      'GET {{host}}/{{sig}}/{{id}}',
      '',
      '###',
      'GET {{host}}/{{sig}}',
      '',
    ].join('\n');
    const at = (needle: string, nth = 0) => {
      let index = -1;
      for (let i = 0; i <= nth; i += 1) index = text.indexOf(needle, index + 1);
      return ipc.explainVariable({ path: `${MOCK_ROOT}/x.http`, text, offset: index + 2, environment: 'local' });
    };
    expect(await at('{{sig}}')).toMatchObject({ value: null, source: { kind: 'preRequest' }, overrides: [] });
    expect(await at('{{host}}')).toMatchObject({
      value: null,
      masked: false,
      source: { kind: 'preRequest' },
      overrides: [{ kind: 'privateEnv' }, { kind: 'publicEnv' }],
    });
    expect(await at('{{id}}')).toMatchObject({ value: '7', source: { kind: 'inline' }, overrides: [{ kind: 'preRequest' }] });
    expect(await at('{{sig}}', 1)).toMatchObject({ source: null });
    expect(await at('{{host}}', 1)).toMatchObject({ source: { kind: 'privateEnv' } });
  });

  it('counts the endpoints the saved files reach and lists the others', async () => {
    const ipc = new MockIpc();
    const full = await ipc.specCoverage({ environment: 'local' });
    expect(full.total).toBe((await ipc.specs()).endpoints.length);
    expect(full).toMatchObject({ covered: full.total, uncovered: [] });

    await ipc.addRemoteSpec('https://status.example/openapi.json');
    const before = await ipc.specCoverage({ environment: 'local' });
    expect(before).toMatchObject({ covered: full.total, total: full.total + 1 });
    expect(before.uncovered.map((e) => `${e.method} ${e.path}`)).toEqual(['GET /status']);

    const file = await ipc.createFile('status.http');
    await ipc.saveFile(file.path, 'GET {{host}}/status\n', (await ipc.readFile(file.path)).hash);
    const after = await ipc.specCoverage({ environment: 'local' });

    expect(after).toMatchObject({ covered: full.total + 1, uncovered: [] });
  });

  it('blocks $env until the folder is trusted, in explanations and sends', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    expect(await ipc.trustNeeds()).toEqual({ trusted: false, envNames: ['API_TOKEN'], outsidePaths: ['../shared/body.json'] });
    expect(await explain(ipc, ADMIN, '{{$env.API_TOKEN}}')).toMatchObject({ source: { kind: 'processEnv' }, blockedByTrust: true, value: null });
    expect(await sendStatistics(ipc)).toMatchObject({ error: { kind: 'resolve.env_not_allowed' } });

    await ipc.setTrust(true);

    expect((await ipc.trustNeeds()).trusted).toBe(true);
    expect(await explain(ipc, ADMIN, '{{$env.API_TOKEN}}')).toMatchObject({ blockedByTrust: false, value: '***' });
    expect(await sendStatistics(ipc)).toMatchObject({ error: null, response: { status: 200 } });
  });

  it('keeps the production pattern and applies it to environments and the guard', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    expect(await ipc.workspaceSettings()).toEqual({ productionPattern: 'prod|production|live' });
    await expect(ipc.saveWorkspaceSettings({ productionPattern: 'prod||live' })).rejects.toMatchObject({ kind: 'usage.invalid_production_pattern' });

    await ipc.saveWorkspaceSettings({ productionPattern: 'staging' });

    expect(await ipc.workspaceSettings()).toEqual({ productionPattern: 'staging' });
    const environments = (await ipc.openWorkspace(MOCK_ROOT)).environments;
    expect(environments.filter((env) => env.production).map((env) => env.name)).toEqual(['staging']);
    const { text } = await ipc.readFile(SHELVES);
    const index = await indexOf(ipc, SHELVES, text, 'Create a shelf');
    const refused = await ipc.send({ path: SHELVES, index, text, environment: 'staging', confirmedProduction: false }, () => {});
    expect(refused).toMatchObject({ started: false, error: { kind: 'usage.production_confirmation_required' } });
  });

  it('converts a curl command and refuses anything else', async () => {
    const ipc = new MockIpc();
    const converted = await ipc.importCurl(`curl -X POST 'https://api.example.test/items' -H 'Accept: application/json' -d 'name=lamp'`);
    expect(converted).toEqual({
      ok: true,
      text: '### Imported from curl\nPOST https://api.example.test/items\nAccept: application/json\nContent-Type: application/x-www-form-urlencoded\n\nname=lamp\n',
    });
    expect(await ipc.importCurl('wget https://x')).toMatchObject({ ok: false });
  });

  it('creates files inside the folder and announces them', async () => {
    const ipc = new MockIpc();
    const events: WorkspaceEvent[] = [];
    await ipc.onWorkspaceEvent((event) => events.push(event));

    const file = await ipc.createFile('./notes/new.http');

    expect(file).toEqual({ path: `${MOCK_ROOT}/notes/new.http`, relative: 'notes/new.http', readOnly: false, outsideRoot: false, requestCount: 0, lastRun: 'notRun' });
    expect(events).toEqual([{ type: 'created', path: `${MOCK_ROOT}/notes/new.http` }]);
    expect((await ipc.readFile(file.path)).text).toBe('');
    await expect(ipc.createFile('notes/new.http')).rejects.toMatchObject({ kind: 'usage.file_exists' });
    await expect(ipc.createFile('../x.http')).rejects.toMatchObject({ kind: 'resolve.path_outside_workspace' });
    await expect(ipc.createFile('/abs.http')).rejects.toMatchObject({ kind: 'resolve.path_outside_workspace' });
    await expect(ipc.createFile('notes.txt')).rejects.toMatchObject({ kind: 'usage.invalid_file_name' });
  });

  it('passes open requests to listeners until they unlisten', async () => {
    const ipc = new MockIpc();
    const opened: string[] = [];
    const unlisten = await ipc.onOpenRequest((path) => opened.push(path));
    ipc.simulateOpenRequest('/work/a');
    unlisten();
    ipc.simulateOpenRequest('/work/b');
    expect(opened).toEqual(['/work/a']);
  });
});

async function sendStatistics(ipc: MockIpc) {
  const { text } = await ipc.readFile(ADMIN);
  let finish: (event: RunEvent) => void = () => {};
  const finished = new Promise<RunEvent>((resolve) => (finish = resolve));
  const index = await indexOf(ipc, ADMIN, text, 'Statistics');
  await ipc.send({ path: ADMIN, index, text, environment: 'local', confirmedProduction: false }, (event) => {
    if (event.type === 'requestFinished') finish(event);
  });
  const event = await finished;
  return event.type === 'requestFinished' ? event.result : null;
}

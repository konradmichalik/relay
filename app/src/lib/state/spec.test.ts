import { describe, expect, it } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { MOCK_FILES, MOCK_ROOT } from '../ipc/mock-data';
import { SpecStore } from './spec.svelte';

const auth = `${MOCK_ROOT}/auth.http`;
const imported = `${MOCK_ROOT}/imported/rest-client.http`;

describe('mock specs', () => {
  it('lists the ready specs with their endpoints and the broken one with file and line', async () => {
    const overview = await new MockIpc({ stepDelayMs: 0 }).specs();
    expect(overview.specs.map((spec) => [spec.id, spec.state])).toEqual([
      ['api/openapi.yaml', 'ready'],
      ['legacy/swagger.json', 'ready'],
      ['docs/broken.openapi.yaml', 'invalid'],
    ]);
    expect(overview.specs[2].problems[0]).toMatchObject({ code: 'spec.invalid_syntax', file: 'docs/broken.openapi.yaml', line: 12 });
    expect(overview.endpoints).toContainEqual(expect.objectContaining({ method: 'POST', path: '/auth/login', summary: 'Log in' }));
  });

  it('matches requests with the environment, reports ambiguous ones and remembers a choice', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const kinds = (await ipc.matchRequests({ path: auth, text: MOCK_FILES['auth.http'], environment: 'local' })).map((m) =>
      m.kind === 'matched' ? `${m.key}: ${m.operation.method} ${m.operation.path}` : `${m.key}: ${m.kind}`,
    );
    expect(kinds).toEqual(['#1: GET /health', 'Log in as a reader: POST /auth/login', 'Current account: GET /account']);

    const query = { path: imported, text: MOCK_FILES['imported/rest-client.http'], environment: 'local' };
    const [session] = await ipc.matchRequests(query);
    expect(session.kind).toBe('ambiguous');
    await ipc.chooseOperation({ path: imported, key: session.key, operation: { specId: 'legacy/swagger.json', method: 'POST', path: '/session' } });
    const [chosen] = await ipc.matchRequests(query);
    expect(chosen).toMatchObject({ kind: 'matched', chosen: true, operation: { specId: 'legacy/swagger.json', summary: 'Open a session' } });
    expect(chosen.kind === 'matched' && chosen.candidates).toHaveLength(2);
  });

  it('says "not in spec" with the methods documented for the path', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const text = 'PUT {{host}}/shelves\n\n###\nGET http://localhost:9/unreachable\n';
    const matches = await ipc.matchRequests({ path: auth, text, environment: 'local' });
    expect(matches.map((m) => (m.kind === 'notInSpec' ? m.methods : m.kind))).toEqual([['POST'], []]);
  });

  it('adds a remote spec only on request, refuses unreachable and non-http URLs, and asks the server of the environment', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    await expect(ipc.addRemoteSpec('ftp://x.example/spec')).rejects.toMatchObject({ kind: 'spec.invalid_url' });
    await expect(ipc.addRemoteSpec('https://unreachable.example/openapi.json')).rejects.toMatchObject({ kind: 'spec.fetch_failed' });
    const added = await ipc.addRemoteSpec('https://bookshelf.example/openapi.json');
    expect(added.source).toMatchObject({ kind: 'remote', url: 'https://bookshelf.example/openapi.json' });
    const asked = await ipc.askServer({ path: auth, text: MOCK_FILES['auth.http'], environment: 'staging' });
    expect(asked.origin).toBe('https://staging.bookshelf.example');
    expect(asked.found).toBe('https://staging.bookshelf.example/v3/api-docs');
    expect((await ipc.specs()).specs.filter((spec) => spec.source.kind === 'remote')).toHaveLength(2);
    await expect(ipc.askServer({ path: null, text: null, environment: 'local' })).rejects.toMatchObject({ kind: 'spec.no_host' });
  });
});

describe('SpecStore', () => {
  it('matches a file at once and loads the docs of an operation once', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    let docCalls = 0;
    const counting = Object.assign(Object.create(ipc) as MockIpc, {
      operationDocs: (ref: Parameters<MockIpc['operationDocs']>[0]) => {
        docCalls++;
        return ipc.operationDocs(ref);
      },
    });
    const store = new SpecStore(counting);
    await store.open();
    expect(store.invalid.map((spec) => spec.id)).toEqual(['docs/broken.openapi.yaml']);

    store.rematch(auth, 'GET {{host}}/account\n', 'local', 0);
    await store.matchNow(auth, MOCK_FILES['auth.http'], 'local');
    expect(store.matches[auth]).toHaveLength(3);
    const login = store.matchFor(auth, 2);
    expect(login?.kind).toBe('matched');

    const ref = { specId: 'api/openapi.yaml', method: 'POST', path: '/auth/login' };
    const [first, second] = await Promise.all([store.loadDocs(ref), store.loadDocs(ref)]);
    expect(first?.summary).toBe('Log in');
    expect(second).toBe(first);
    expect(docCalls).toBe(1);
    expect(store.docsOf(ref)).toBe(first);
  });

  it('reports remote errors and reloads the overview after a remote spec was added', async () => {
    const store = new SpecStore(new MockIpc({ stepDelayMs: 0 }));
    await store.open();
    expect(await store.addRemote('https://unreachable.example/spec.json')).toBe(false);
    expect(store.error).toContain('connection refused');
    expect(await store.addRemote(' https://bookshelf.example/openapi.json ')).toBe(true);
    expect(store.error).toBeNull();
    expect(store.notice).toBe('Loaded Bookshelf status API');
    expect(store.endpoints.some((endpoint) => endpoint.path === '/status')).toBe(true);
  });
});

describe('the spec screen', () => {
  const ref = { specId: 'api/openapi.yaml', method: 'POST', path: '/auth/login' };

  it('shows one spec, selects an operation in it and goes back to the list', () => {
    const store = new SpecStore(new MockIpc({ stepDelayMs: 0 }));
    expect(store.screen).toBeNull();

    store.showScreen('api/openapi.yaml');
    expect(store.screen).toEqual({ specId: 'api/openapi.yaml', selected: null });

    store.selectOperation(ref);
    expect(store.screen?.selected).toEqual(ref);
    store.selectOperation(null);
    expect(store.screen?.selected).toBeNull();

    store.closeScreen();
    expect(store.screen).toBeNull();
  });

  it('opens on another spec with nothing selected', () => {
    const store = new SpecStore(new MockIpc({ stepDelayMs: 0 }));
    store.showScreen('api/openapi.yaml');
    store.selectOperation(ref);

    store.showScreen('legacy/swagger.json');

    expect(store.screen).toEqual({ specId: 'legacy/swagger.json', selected: null });
  });

  it('is dropped with a new workspace', async () => {
    const store = new SpecStore(new MockIpc({ stepDelayMs: 0 }));
    store.showScreen('api/openapi.yaml');

    await store.open();

    expect(store.screen).toBeNull();
  });
});

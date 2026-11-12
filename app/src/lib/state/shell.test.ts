// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { applyFont, applyTextSize, readFont, readTextSize } from './appearance';
import { fakeIpc, UNTRUSTED } from './fakeIpc';
import { checkNewFileName, openTarget } from './paths';
import { showPrompt } from './trust';

const CATALOG = `${MOCK_ROOT}/catalog.http`;

async function setup(overrides: Parameters<typeof fakeIpc>[0] = {}) {
  const fake = fakeIpc(overrides);
  const app = new AppState(fake.ipc);
  await app.openFolder(MOCK_ROOT);
  return { app, ...fake };
}

const settle = (ms = 20): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

afterEach(() => localStorage.clear());

describe('trust prompt rules', () => {
  const needs = UNTRUSTED;

  it('shows for an untrusted folder that uses $env or outside paths', () => {
    expect(showPrompt({ needs, dismissed: false, offered: false })).toBe(true);
    expect(showPrompt({ needs: { ...needs, envNames: [], outsidePaths: [] }, dismissed: false, offered: false })).toBe(false);
    expect(showPrompt({ needs: { ...needs, trusted: true }, dismissed: false, offered: true })).toBe(false);
    expect(showPrompt({ needs: null, dismissed: false, offered: true })).toBe(false);
  });

  it('stays away after "Not now" until a request is blocked', () => {
    expect(showPrompt({ needs, dismissed: true, offered: false })).toBe(false);
    expect(showPrompt({ needs, dismissed: true, offered: true })).toBe(true);
  });
});

describe('trust store', () => {
  it('prompts on open, trusts the folder and can revoke it', async () => {
    const { app } = await setup();
    expect(app.trust.visible).toBe(true);
    expect(app.trust.needs?.envNames).toEqual(['API_TOKEN']);
    await app.trust.trust();
    expect(app.trust.needs?.trusted).toBe(true);
    expect(app.trust.visible).toBe(false);
    await app.trust.revoke();
    expect(app.trust.needs?.trusted).toBe(false);
    expect(app.trust.visible).toBe(false);
  });

  it('offers trust again when a result fails with a trust error', async () => {
    const { app } = await setup();
    app.trust.notNow();
    expect(app.trust.visible).toBe(false);
    app.trust.offer('transport.refused');
    expect(app.trust.visible).toBe(false);
    app.trust.offer('resolve.env_not_allowed');
    expect(app.trust.visible).toBe(true);
    expect(app.trust.offered).toBe(true);
  });

  it('reacts to a refused send with a trust error', async () => {
    const { app } = await setup({
      send: async () => ({ started: false, error: { kind: 'resolve.path_outside_workspace', message: 'outside' } }),
    });
    app.trust.notNow();
    await app.tabs.open(CATALOG, false);
    await app.runs.send(app.tabs.active!.outline!.requests[0].index);
    expect(app.trust.offered).toBe(true);
    expect(app.trust.visible).toBe(true);
  });
});

describe('workspace settings', () => {
  it('rejects an empty pattern without calling the backend', async () => {
    let saved = 0;
    const { app } = await setup({
      saveWorkspaceSettings: async () => {
        saved++;
      },
    });
    await app.settings.show();
    expect(app.settings.pattern).toBe('prod|production|live');
    app.settings.pattern = '   ';
    expect(await app.settings.savePattern()).toBe(false);
    expect(app.settings.error).toBe('Enter at least one word.');
    expect(saved).toBe(0);
  });

  it('shows the backend validation message and keeps the typed value', async () => {
    const { app } = await setup({
      saveWorkspaceSettings: () => Promise.reject({ kind: 'usage.invalid_production_pattern', message: 'Invalid pattern: unclosed group' }),
    });
    await app.settings.show();
    app.settings.pattern = 'prod|(live';
    expect(await app.settings.savePattern()).toBe(false);
    expect(app.settings.error).toBe('Invalid pattern: unclosed group');
    expect(app.settings.pattern).toBe('prod|(live');
    expect(app.settings.saved).toBe('prod|production|live');
  });

  it('saves a valid pattern and refreshes the environments', async () => {
    const { app } = await setup();
    let refreshed = 0;
    const refresh = app.workspace.refresh.bind(app.workspace);
    app.workspace.refresh = async () => {
      refreshed++;
      await refresh();
    };
    await app.settings.show();
    app.settings.pattern = ' prod|live ';
    expect(await app.settings.savePattern()).toBe(true);
    expect(app.settings.saved).toBe('prod|live');
    expect(app.settings.error).toBeNull();
    expect(refreshed).toBe(1);
  });
});

describe('text size', () => {
  it('persists the choice and applies it as a root variable', async () => {
    const { app } = await setup();
    expect(readTextSize()).toBe('default');
    app.settings.setTextSize('large');
    expect(readTextSize()).toBe('large');
    expect(document.documentElement.style.getPropertyValue('--text-scale')).toBe('1.16');
    expect(new AppState(fakeIpc().ipc).settings.textSize).toBe('large');
    applyTextSize('default');
  });

  it('falls back to the default for a stored value it does not know', () => {
    localStorage.setItem('relay.textSize', '"huge"');
    expect(readTextSize()).toBe('default');
  });

  it('switches between IBM Plex and the system font and keeps the choice (D8)', async () => {
    const { app } = await setup();
    expect(readFont()).toBe('plex');
    app.settings.setFont('system');
    expect(readFont()).toBe('system');
    expect(document.documentElement.dataset.font).toBe('system');
    expect(new AppState(fakeIpc().ipc).settings.font).toBe('system');
    applyFont('plex');
    expect(document.documentElement.dataset.font).toBe('plex');
    localStorage.setItem('relay.font', '"comic"');
    expect(readFont()).toBe('plex');
  });
});

describe('new file names', () => {
  it('adds .http and keeps the file inside the folder', () => {
    expect(checkNewFileName(' api/users ')).toEqual({ ok: true, relative: 'api/users.http' });
    expect(checkNewFileName('legacy.rest')).toEqual({ ok: true, relative: 'legacy.rest' });
    expect(checkNewFileName('')).toEqual({ ok: false, error: 'create.name.empty' });
    expect(checkNewFileName('../x')).toEqual({ ok: false, error: 'create.name.outside' });
    expect(checkNewFileName('/etc/x')).toEqual({ ok: false, error: 'create.name.outside' });
  });
});

describe('create file flow', () => {
  it('creates, lists and opens the new file', async () => {
    const { app } = await setup();
    expect(await app.createFile('scratch')).toBeNull();
    const path = `${MOCK_ROOT}/scratch.http`;
    expect(app.workspace.fileByPath(path)).toBeTruthy();
    expect(app.tabs.activePath).toBe(path);
    expect(app.tabs.active?.text).toBe('');
  });

  it('returns the backend message when the file exists', async () => {
    const { app } = await setup({ createFile: () => Promise.reject({ kind: 'usage.file_exists', message: 'catalog.http exists' }) });
    expect(await app.createFile('catalog')).toBe('catalog.http exists');
    expect(app.tabs.tabs).toHaveLength(0);
  });

  it('turns a pasted curl command into a new file', async () => {
    const { app } = await setup();
    expect(await app.createFromCurl('curl https://example.test/books', 'books')).toBeNull();
    expect(app.tabs.activePath).toBe(`${MOCK_ROOT}/books.http`);
    expect(app.tabs.active?.text).toBe('GET https://example.test/books\n');
  });

  it('reports a command it cannot convert and creates nothing', async () => {
    const { app } = await setup();
    expect(await app.createFromCurl('wget x', 'books')).toBe('not a curl command');
    expect(await app.createFromCurl('  ', 'books')).toBe('Paste a curl command first.');
    expect(app.workspace.fileByPath(`${MOCK_ROOT}/books.http`)).toBeUndefined();
  });
});

describe('editor paste', () => {
  it('returns converted text', async () => {
    const { app } = await setup();
    expect(await app.convertPaste('curl https://example.test/')).toBe('GET https://example.test/\n');
    expect(app.toasts.items).toHaveLength(0);
  });

  it('pastes as is with a notice when conversion fails', async () => {
    const { app } = await setup();
    expect(await app.convertPaste('curl')).toBeNull();
    expect(app.toasts.items.map((toast) => toast.message)).toEqual(['not a curl command']);
  });

  it('also falls back when the command rejects', async () => {
    const { app } = await setup({ importCurl: () => Promise.reject({ kind: 'x', message: 'boom' }) });
    expect(await app.convertPaste('curl x')).toBeNull();
    expect(app.toasts.items[0]?.message).toBe('boom');
  });
});

describe('open requests', () => {
  it('maps paths to a folder and a file', () => {
    expect(openTarget('/p/api/', null)).toEqual({ root: '/p/api', file: null });
    expect(openTarget('/p/api', '/p/api')).toEqual({ root: null, file: null });
    expect(openTarget('/p/api/auth.http', '/p')).toEqual({ root: null, file: '/p/api/auth.http' });
    expect(openTarget('/q/auth.http', '/p')).toEqual({ root: '/q', file: '/q/auth.http' });
  });

  it('opens a file of the open folder without sending anything', async () => {
    let sent = 0;
    const { app, openRequest } = await setup({
      send: async () => {
        sent++;
        return { started: false, error: { kind: 'x', message: 'x' } };
      },
    });
    const stop = await app.listen();
    openRequest(CATALOG);
    await settle();
    expect(app.tabs.activePath).toBe(CATALOG);
    expect(sent).toBe(0);
    stop();
  });

  it('opens another folder as the workspace', async () => {
    const fake = fakeIpc();
    const app = new AppState(fake.ipc);
    const stop = await app.listen();
    fake.openRequest(`${MOCK_ROOT}/`);
    await settle();
    expect(app.workspace.workspace?.root).toBe(MOCK_ROOT);
    expect(app.trust.needs).toEqual(UNTRUSTED);
    stop();
  });
});

// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { dispatch } from '../commands';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import VariablesPanel from './VariablesPanel.svelte';

let cleanup: (() => void) | null = null;

afterEach(() => {
  cleanup?.();
  cleanup = null;
  localStorage.clear();
  document.body.innerHTML = '';
});

async function setup() {
  const fake = fakeIpc();
  const app = new AppState(fake.ipc);
  cleanup = app.registerCommands();
  await app.openFolder(MOCK_ROOT);
  app.workspace.selectEnvironment('local');
  await app.tabs.open(`${MOCK_ROOT}/auth.http`, false);
  dispatch('view.variables');
  const onBack = vi.fn();
  render(VariablesPanel, { app, onBack });
  await screen.findByRole('table', { name: 'Variables' });
  return { app, fake, onBack };
}

const row = (name: string) => {
  const header = screen.getAllByRole('rowheader').find((cell) => cell.querySelector('code')?.textContent === name);
  if (!header) throw new Error(`no row for ${name}`);
  return header.closest('tr') as HTMLTableRowElement;
};

describe('VariablesPanel', () => {
  it('opens with ⌘⇧E and lists missing names first, private values masked with their file and line', async () => {
    const { app } = await setup();

    expect(app.variables.open).toBe(true);
    const names = screen.getAllByRole('rowheader').map((cell) => cell.querySelector('code')?.textContent);
    expect(names).toEqual(['token', 'host', 'password']);
    expect(within(row('token')).getByText('missing')).toBeTruthy();
    expect(row('host').textContent).toContain('***');
    expect(row('host').textContent).toContain('http-client.private.env.json:3');
    expect(row('host').textContent).toContain('Overrides');
    expect(document.body.textContent).not.toContain('local-secret');
    expect(screen.getByRole('status').textContent).toBe('3 variables · 1 missing');
  });

  it('reveals one value only on request and hides it again', async () => {
    await setup();

    const toggle = within(row('password')).getByRole('button', { name: 'Reveal the value of password' });
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    toggle.focus();
    await fireEvent.click(toggle);

    await waitFor(() => expect(row('password').textContent).toContain('local-secret'));
    expect(row('host').textContent).not.toContain('localhost');
    expect(toggle.isConnected && toggle.getAttribute('aria-pressed')).toBe('true');
    expect(document.activeElement).toBe(toggle);
    await fireEvent.click(toggle);
    expect(row('password').textContent).not.toContain('local-secret');
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
  });

  it('takes focus into the search field, where ⎋ clears the text before it closes the screen', async () => {
    const { onBack } = await setup();
    const search = screen.getByRole('searchbox', { name: 'Search variables' }) as HTMLInputElement;
    expect(document.activeElement).toBe(search);
    await fireEvent.input(search, { target: { value: 'host' } });

    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    search.dispatchEvent(escape);

    expect(escape.defaultPrevented).toBe(true);
    await waitFor(() => expect(search.value).toBe(''));
    const again = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    search.dispatchEvent(again);
    expect(again.defaultPrevented).toBe(false);
    expect(onBack).not.toHaveBeenCalled();
  });

  it('filters to missing names and searches by file', async () => {
    const { app } = await setup();

    app.variables.filter = 'missing';
    await waitFor(() => expect(screen.getAllByRole('rowheader')).toHaveLength(1));
    app.variables.filter = 'all';
    await fireEvent.input(screen.getByRole('searchbox', { name: 'Search variables' }), { target: { value: 'private' } });
    await waitFor(() => expect(screen.getAllByRole('rowheader').map((cell) => cell.querySelector('code')?.textContent)).toEqual(['host', 'password']));
  });

  it('saves a missing value into the private env file and lists it as private', async () => {
    const { fake } = await setup();
    const save = vi.spyOn(fake.ipc, 'savePrivateVariable');

    await fireEvent.input(within(row('token')).getByLabelText('Value for token'), { target: { value: 't-123' } });
    await fireEvent.click(within(row('token')).getByRole('button', { name: 'Save to private env file' }));

    await waitFor(() => expect(row('token').textContent).toContain('Private env file'));
    await waitFor(() => expect(document.activeElement).toBe(within(row('token')).getByRole('rowheader')));
    expect(save).toHaveBeenCalledWith({ path: `${MOCK_ROOT}/auth.http`, environment: 'local', name: 'token', value: 't-123' });
    expect(row('token').textContent).not.toContain('t-123');
  });

  it('opens the file of an in-place variable at its line and clears session globals', async () => {
    const { app, fake } = await setup();
    const path = `${MOCK_ROOT}/auth.http`;
    app.tabs.update(path, { text: `@page = 2\n${app.tabs.get(path)?.text ?? ''}` });
    const clear = vi.spyOn(fake.ipc, 'clearGlobals');

    await fireEvent.click(await screen.findByRole('button', { name: 'Open auth.http at line 1' }, { timeout: 2000 }));

    await waitFor(() => expect(app.tabs.reveal).toMatchObject({ path, line: 1 }));
    expect(screen.getByRole('button', { name: 'Clear session globals' }).getAttribute('aria-disabled')).toBe('true');
    await app.variables.clearGlobals();
    expect(clear).toHaveBeenCalledOnce();
  });

  it('switches the environment in place', async () => {
    const { app } = await setup();

    await fireEvent.change(screen.getByRole('combobox', { name: 'Environment' }), { target: { value: 'production' } });

    expect(app.workspace.environmentName).toBe('production');
    await waitFor(() => expect(within(row('password')).getByText('missing')).toBeTruthy());
  });
});

describe('The layout of the variables screen', () => {
  it('keeps the header to a title bar with the count and one toolbar row, the globals as an icon button', async () => {
    const { app } = await setup();
    const header = document.querySelector('.header');
    expect(header?.querySelector('[role="status"]')?.textContent).toBe('3 variables · 1 missing');
    expect(screen.getByRole('searchbox', { name: 'Search variables' })).toBeTruthy();
    expect(document.querySelector('.search-label')).toBeNull();
    const clear = screen.getByRole('button', { name: 'Clear session globals' });
    expect(clear.querySelector('svg')).not.toBeNull();
    expect(clear.closest('.toolbar')?.children).toHaveLength(3);
    expect(app.variables.open).toBe(true);
  });

  it('keeps the clear button focusable when there are no globals, instead of dropping focus after a clear', async () => {
    const { app } = await setup();
    const clear = vi.spyOn(app.variables, 'clearGlobals');
    const button = screen.getByRole('button', { name: 'Clear session globals' });
    expect(button.getAttribute('aria-disabled')).toBe('true');
    expect(button.hasAttribute('disabled')).toBe(false);
    await fireEvent.click(button);
    expect(clear).not.toHaveBeenCalled();
  });

  it('puts the source under the value, so a long value is never squeezed into a narrow column', async () => {
    await setup();
    expect(screen.getAllByRole('columnheader').map((cell) => cell.textContent)).toEqual(['Name', 'Value and source']);
    const host = row('host');
    expect(host.querySelectorAll('td')).toHaveLength(1);
    const cell = host.querySelector('td');
    expect(cell?.querySelector('.value-line')?.textContent).toContain('***');
    expect(cell?.querySelector('.source')?.textContent).toContain('http-client.private.env.json:3');
  });
});

describe('The file filter of the variables screen', () => {
  it('ends when another file becomes active, but a search the user typed stays', async () => {
    const { app } = await setup();
    const file = app.workspace.workspace?.envFiles[1];
    if (!file) throw new Error('no env file');

    app.showVariables(file);
    expect(app.variables.query).toBe(file.relative);
    await app.tabs.open(`${MOCK_ROOT}/catalog.http`, false);
    await waitFor(() => expect(app.variables.query).toBe(''));

    app.variables.query = 'host';
    await app.tabs.open(`${MOCK_ROOT}/auth.http`, false);
    await waitFor(() => expect(app.variables.open).toBe(true));
    expect(app.variables.query).toBe('host');
  });

  it('ends when the screen closes', async () => {
    const { app } = await setup();
    const file = app.workspace.workspace?.envFiles[1];
    if (!file) throw new Error('no env file');

    app.showVariables(file);
    app.variables.close();

    expect(app.variables.query).toBe('');
  });
});

describe('Variables opened from an env file in the sidebar', () => {
  async function workspaceWithoutFile() {
    const queries: { path: string | null }[] = [];
    const fake = fakeIpc({
      variableOverview: async (query) => {
        queries.push(query);
        return [];
      },
    });
    const app = new AppState(fake.ipc);
    await app.openFolder(MOCK_ROOT);
    const files = app.workspace.workspace?.envFiles ?? [];
    return { app, queries, files };
  }

  it('looks next to the clicked file and shows only what that file defines', async () => {
    const { app, queries, files } = await workspaceWithoutFile();
    const [first, second] = [files[0], files[1]];

    app.showVariables(first);
    await app.variables.reload();
    expect(app.variables.open).toBe(true);
    expect(app.variables.query).toBe(first.relative);
    expect(queries.at(-1)?.path).toBe(first.path);

    app.showVariables(second);
    await app.variables.reload();
    expect(app.variables.query).toBe(second.relative);
    expect(queries.at(-1)?.path).toBe(second.path);
  });

  it('prefers the clicked file to the open one for the lookup and goes back to the open one when another file is active', async () => {
    const queries: { path: string | null; text: string | null }[] = [];
    const fake = fakeIpc({
      variableOverview: async (query) => {
        queries.push(query);
        return [];
      },
    });
    const app = new AppState(fake.ipc);
    await app.openFolder(MOCK_ROOT);
    const env = app.workspace.workspace?.envFiles[1];
    if (!env) throw new Error('no env file');
    await app.tabs.open(`${MOCK_ROOT}/auth.http`, false);

    app.showVariables(env);
    await app.variables.reload();
    expect(queries.at(-1)).toEqual(expect.objectContaining({ path: env.path, text: null }));

    await app.tabs.open(`${MOCK_ROOT}/catalog.http`, false);
    await app.variables.reload();
    expect(queries.at(-1)?.path).toBe(`${MOCK_ROOT}/catalog.http`);
    expect(app.variables.query).toBe('');
  });

  it('keeps showing the screen on another click on the same file instead of switching it off', async () => {
    const { app, files } = await workspaceWithoutFile();

    app.showVariables(files[0]);
    app.showVariables(files[0]);

    expect(app.variables.open).toBe(true);
  });

  it('starts from the first env file when no file is open, so ⌘⇧E finds env files below the root', async () => {
    const { app, queries, files } = await workspaceWithoutFile();

    app.toggleVariables();
    await app.variables.reload();

    expect(queries.at(-1)?.path).toBe(files[0].path);
  });
});

describe('The response column shows one screen at a time', () => {
  it('takes the spec screen from the variables screen and the other way round, and the runner from both', async () => {
    const fake = fakeIpc();
    const app = new AppState(fake.ipc);
    await app.openFolder(MOCK_ROOT);

    app.showSpec('api/openapi.yaml');
    expect(app.specs.screen?.specId).toBe('api/openapi.yaml');

    app.showVariables();
    expect(app.variables.open).toBe(true);
    expect(app.specs.screen).toBeNull();

    app.showSpec('api/openapi.yaml');
    expect(app.variables.open).toBe(false);
    expect(app.runs.runner.open).toBe(false);
  });
});

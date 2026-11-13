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
    expect(screen.getByRole('button', { name: 'Clear session globals' }).hasAttribute('disabled')).toBe(true);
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

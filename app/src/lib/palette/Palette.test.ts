// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import Palette from './Palette.svelte';

let cleanup: (() => void) | null = null;

afterEach(() => {
  cleanup?.();
  cleanup = null;
  localStorage.clear();
  document.body.innerHTML = '';
});

async function setup() {
  const app = new AppState(fakeIpc().ipc);
  cleanup = app.registerCommands();
  await app.openFolder(MOCK_ROOT);
  app.workspace.selectEnvironment('local');
  render(Palette, { app });
  return app;
}

async function openPalette(app: AppState) {
  app.palette.show();
  await app.palette.load();
  const input = await screen.findByRole('combobox', { name: 'Search requests, endpoints, commands and variables' });
  return input as HTMLInputElement;
}

const options = () => screen.getAllByRole('option');
const selected = () => options().find((option) => option.getAttribute('aria-selected') === 'true');

describe('Palette', () => {
  it('lists requests of every file, spec endpoints, commands with shortcuts and masked variables in groups', async () => {
    const app = await setup();
    await openPalette(app);
    const groups = screen.getAllByRole('group');
    expect(groups.map((group) => group.getAttribute('aria-labelledby'))).toEqual([
      'palette-group-request',
      'palette-group-endpoint',
      'palette-group-command',
      'palette-group-variable',
    ]);
    expect(within(groups[0]).getAllByText('shelves/shelves.http').length).toBeGreaterThan(0);
    // Matched requests are counted; `/session` is ambiguous between the two specs, so it has none.
    expect(within(groups[1]).getByText('/shelves').closest('[role="option"]')?.textContent).toContain('1 request');
    expect(within(groups[1]).getByText('/admin/import').closest('[role="option"]')?.textContent).toContain('1 request');
    expect(within(groups[1]).getByText('/catalog/books/{id}/cover.png').closest('[role="option"]')?.textContent).toContain('1 request');
    expect(within(groups[1]).getAllByText('/session')[0].closest('[role="option"]')?.textContent).toContain('No request yet, ⌥↵ creates one');
    const send = within(groups[2]).getByText('Send Request').closest('[role="option"]');
    expect(send?.textContent).toContain('⌘↵');
    expect(within(groups[2]).queryByText('Jump to…')).toBeNull();
    const password = within(groups[3]).getByText('password').closest('[role="option"]');
    expect(password?.textContent).toContain('***');
    expect(password?.textContent).toContain('private');
    expect(password?.textContent).not.toContain('local-secret');
  });

  it('filters as you type, keeps the active option in aria-activedescendant and announces the count', async () => {
    const app = await setup();
    const input = await openPalette(app);
    await fireEvent.input(input, { target: { value: '>sidebar' } });
    expect(options().map((option) => option.textContent?.trim())).toEqual([expect.stringContaining('Toggle Sidebar')]);
    expect(input.getAttribute('aria-activedescendant')).toBe(selected()?.id);
    expect(screen.getByRole('status').textContent).toBe('1 result');
    await fireEvent.input(input, { target: { value: 'zzzz' } });
    expect(screen.queryAllByRole('option')).toHaveLength(0);
    expect(screen.getByText('Nothing matches “zzzz”')).toBeTruthy();
    expect(screen.getByRole('status').textContent).toBe('0 results');
  });

  it('moves with the arrows, Home and End, wrapping at the ends', async () => {
    const app = await setup();
    const input = await openPalette(app);
    const all = options();
    expect(selected()).toBe(all[0]);
    await fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(selected()).toBe(all[1]);
    await fireEvent.keyDown(input, { key: 'End' });
    expect(selected()).toBe(all.at(-1));
    await fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(selected()).toBe(all[0]);
    await fireEvent.keyDown(input, { key: 'ArrowUp' });
    expect(selected()).toBe(all.at(-1));
    await fireEvent.keyDown(input, { key: 'Home' });
    expect(selected()).toBe(all[0]);
  });

  it('runs the chosen command with ↵ and closes', async () => {
    const app = await setup();
    const input = await openPalette(app);
    const before = app.environmentRequest;
    await fireEvent.input(input, { target: { value: '>environment' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    expect(app.environmentRequest).toBe(before + 1);
    expect(app.palette.open).toBe(false);
  });

  it('opens a request picked with the mouse', async () => {
    const app = await setup();
    const input = await openPalette(app);
    await fireEvent.input(input, { target: { value: '#create a shelf' } });
    await fireEvent.click(options()[0]);
    await waitFor(() => expect(app.tabs.activePath).toBe(`${MOCK_ROOT}/shelves/shelves.http`));
    expect(app.palette.open).toBe(false);
  });

  it('opens the request of an endpoint with ↵ and appends a new one with ⌥↵', async () => {
    const app = await setup();
    await app.tabs.open(`${MOCK_ROOT}/auth.http`, false);
    let input = await openPalette(app);
    await fireEvent.input(input, { target: { value: '/login' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(app.tabs.activePath).toBe(`${MOCK_ROOT}/auth.http`));
    expect(app.tabs.active?.activeRequest).toBe(2);
    expect(app.insertRequest).toBeNull();

    input = await openPalette(app);
    await fireEvent.input(input, { target: { value: '/login' } });
    await fireEvent.keyDown(input, { key: 'Enter', altKey: true });
    await waitFor(() => expect(app.insertRequest?.path).toBe(`${MOCK_ROOT}/auth.http`));
    expect(app.palette.open).toBe(false);
    expect(app.insertRequest?.text).toBe(
      '### Log in\nPOST {{host}}/auth/login\nContent-Type: application/json\n\n{\n  "user": "reader",\n  "password": "secret"\n}\n',
    );
  });

  it('closes with ⎋ and returns focus to where it was', async () => {
    const app = await setup();
    const before = document.createElement('button');
    document.body.append(before);
    before.focus();
    const input = await openPalette(app);
    expect(document.activeElement).toBe(input);
    await fireEvent.keyDown(input, { key: 'Escape' });
    expect(app.palette.open).toBe(false);
    expect(document.activeElement).toBe(before);
  });
});

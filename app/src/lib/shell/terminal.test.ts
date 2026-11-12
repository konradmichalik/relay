// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import type { CliState, CliStatus, Ipc } from '../ipc/contract';
import { MockIpc, type MockOptions } from '../ipc/mock';
import { offersInstall, refusalMessage, TerminalStore } from '../state/terminal.svelte';
import SettingsTerminal from './SettingsTerminal.svelte';
import Welcome from './Welcome.svelte';

function store(options: MockOptions = {}, overrides: Partial<Ipc> = {}): TerminalStore {
  const ipc = Object.assign(new MockIpc({ stepDelayMs: 0, ...options }), overrides) as Ipc;
  return new TerminalStore(ipc);
}

function welcome(terminal: TerminalStore): void {
  render(Welcome, { recent: [], terminal, onOpen: () => {}, onOpenRecent: () => {}, onOpenExample: () => {} });
}

const status = (state: CliState, path: string | null, bundled = true): CliStatus => ({
  state,
  path,
  linkPath: '/usr/local/bin/relay',
  bundled,
});

describe('offersInstall', () => {
  it('stands back for Homebrew, its own link, a foreign relay at the link and builds without the CLI', () => {
    expect(offersInstall(null)).toBe(false);
    expect(offersInstall(status('notInstalled', null))).toBe(true);
    expect(offersInstall(status('stale', '/usr/local/bin/relay'))).toBe(true);
    expect(offersInstall(status('other', '/Users/a/.cargo/bin/relay'))).toBe(true);
    expect(offersInstall(status('other', '/usr/local/bin/relay'))).toBe(false);
    expect(offersInstall(status('homebrew', '/opt/homebrew/bin/relay'))).toBe(false);
    expect(offersInstall(status('installed', '/usr/local/bin/relay'))).toBe(false);
    expect(offersInstall(status('notInstalled', null, false))).toBe(false);
  });

  it('words known refusals itself and passes others on', () => {
    expect(refusalMessage({ kind: 'cli.cancelled', message: 'x' }, '/usr/local/bin/relay')).toBe('Cancelled. Nothing changed.');
    expect(refusalMessage({ kind: 'cli.conflict', message: 'x' }, '/usr/local/bin/relay')).toBe(
      '/usr/local/bin/relay belongs to another relay. Nothing changed.',
    );
    expect(refusalMessage({ kind: 'cli.install_failed', message: 'disk full' }, '/x')).toBe('disk full');
  });
});

describe('Welcome', () => {
  it('offers the install and announces the result', async () => {
    const terminal = store();
    welcome(terminal);
    const install = await screen.findByRole('button', { name: 'Install command line tool' });
    expect(install.getAttribute('aria-describedby')).toBe('welcome-install-hint');

    await fireEvent.click(install);

    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Installed. Open a new terminal window and run relay .'));
    expect(screen.queryByRole('button', { name: 'Install command line tool' })).toBeNull();
    expect(terminal.status?.state).toBe('installed');
  });

  it.each(['homebrew', 'installed'] as const)('hides the install when relay comes from %s', async (cliState) => {
    const terminal = store({ cliState });
    welcome(terminal);
    await waitFor(() => expect(terminal.status?.state).toBe(cliState));
    expect(screen.queryByRole('button', { name: 'Install command line tool' })).toBeNull();
  });
});

describe('SettingsTerminal', () => {
  it('shows the status, reinstalls, uninstalls and lists the local ijhttp', async () => {
    const terminal = store({ cliState: 'installed' });
    render(SettingsTerminal, { terminal });

    expect(await screen.findByText('Installed by this app.')).toBeTruthy();
    expect(screen.getByText('Version 2025.2 (252.23892.409)')).toBeTruthy();
    expect(screen.getByText('/opt/homebrew/bin/ijhttp')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Reinstall' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Uninstall' }));

    await waitFor(() => expect(screen.getByText('Not installed.')).toBeTruthy());
    expect(screen.getAllByRole('status')[0].textContent).toBe('Uninstalled. /usr/local/bin/relay is removed.');
    expect(screen.getByRole('button', { name: 'Install command line tool' })).toBeTruthy();
  });

  it('reports a cancelled prompt and keeps the status', async () => {
    const terminal = store({}, { installCli: () => Promise.reject({ kind: 'cli.cancelled', message: 'cancelled' }) });
    render(SettingsTerminal, { terminal });

    await fireEvent.click(await screen.findByRole('button', { name: 'Install command line tool' }));

    await waitFor(() => expect(screen.getAllByRole('status')[0].textContent).toBe('Cancelled. Nothing changed.'));
    expect(screen.getByText('Not installed.')).toBeTruthy();
  });

  it('explains Homebrew, a build without the CLI and a missing ijhttp without offering actions', async () => {
    const brew = store({ cliState: 'homebrew', ijhttp: null });
    const { unmount } = render(SettingsTerminal, { terminal: brew });
    expect(await screen.findByText('Installed with Homebrew.')).toBeTruthy();
    expect(screen.getByText('/opt/homebrew/bin/relay')).toBeTruthy();
    expect(await screen.findByText('Not found.')).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
    unmount();

    render(SettingsTerminal, { terminal: store({ cliBundled: false }) });
    expect(await screen.findByText(/This build does not include the command line tool/)).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('checks ijhttp only once per window', async () => {
    let calls = 0;
    const terminal = store({}, { localIjhttp: async () => (calls++, null) });
    await Promise.all([terminal.loadIjhttp(), terminal.loadIjhttp()]);
    await terminal.loadIjhttp();
    expect(calls).toBe(1);
    expect(terminal.ijhttp).toBeNull();
  });
});

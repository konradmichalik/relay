// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Ipc } from '../ipc/contract';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import Settings from './Settings.svelte';
import Toasts from './Toasts.svelte';

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});

async function openGeneral(overrides: Partial<Ipc> = {}): Promise<{ app: AppState; ipc: Ipc }> {
  const { ipc } = fakeIpc(overrides);
  const app = new AppState(ipc, vi.fn());
  await app.openFolder(MOCK_ROOT);
  await app.settings.show('general');
  render(Settings, { settings: app.settings, trust: app.trust, terminal: app.terminal, workspaceName: 'bookshelf' });
  return { app, ipc };
}

describe('Settings › General › Updates', () => {
  it('is off by default, says what it sends and offers no check while off', async () => {
    const checkForUpdates = vi.fn();
    const { app } = await openGeneral({ checkForUpdates });
    await waitFor(() => expect(app.settings.update).toEqual({ kind: 'off' }));
    const toggle = screen.getByRole('checkbox', { name: 'Check for updates' }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(screen.getByRole('group', { name: 'Updates' }).getAttribute('aria-describedby')).toBe('updates-hint');
    expect(screen.getByText(/At most once a day after launch.*GitHub releases API.*nothing else is sent/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Check now' })).toBeNull();
    expect(checkForUpdates).not.toHaveBeenCalled();
  });

  it('stores the choice, checks on demand and opens the fixed release page', async () => {
    const { app, ipc } = await openGeneral();
    const openLink = vi.spyOn(app.settings, 'openLink').mockResolvedValue();
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Check for updates' }));
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Not checked yet.'));
    expect(await ipc.appSettings()).toEqual({ language: 'system', checkForUpdates: true });

    await fireEvent.click(screen.getByRole('button', { name: 'Check now' }));
    await waitFor(() => expect(screen.getByRole('status').textContent).toMatch(/^relay 0\.2\.0 is available\. Last checked .+\.$/));
    await fireEvent.click(screen.getByRole('button', { name: 'Open release page' }));
    expect(openLink).toHaveBeenCalledWith({ release: '0.2.0' });
  });

  it('shows why Check now failed', async () => {
    const checkForUpdates = vi.fn(async () => {
      throw { kind: 'app.update_check', message: 'timed out' };
    });
    const { app } = await openGeneral({ checkForUpdates });
    await app.settings.setCheckForUpdates(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Check now' }));
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('The check failed: timed out'));
    expect(checkForUpdates).toHaveBeenCalledWith(true);
  });

  it('a language change keeps the setting', async () => {
    const { app, ipc } = await openGeneral();
    await app.settings.setCheckForUpdates(true);
    await app.settings.setLanguage('de');
    expect(await ipc.appSettings()).toEqual({ language: 'de', checkForUpdates: true });
  });
});

describe('update toast at launch', () => {
  async function launch(overrides: Partial<Ipc>, enabled = true): Promise<AppState> {
    const { ipc } = fakeIpc(overrides);
    await ipc.saveAppSettings({ language: 'system', checkForUpdates: enabled });
    const app = new AppState(ipc, vi.fn());
    render(Toasts, { toasts: app.toasts });
    await app.start();
    return app;
  }

  it('announces a newer version with an action that opens the release page', async () => {
    const app = await launch({});
    const openLink = vi.spyOn(app.settings, 'openLink').mockResolvedValue();
    const region = screen.getByRole('status');
    await waitFor(() => expect(region.textContent).toContain('relay 0.2.0 is available'));
    expect(region.getAttribute('aria-live')).toBe('polite');
    await fireEvent.click(screen.getByRole('button', { name: 'Open release page' }));
    expect(openLink).toHaveBeenCalledWith({ release: '0.2.0' });
    expect(app.toasts.items).toEqual([]);
  });

  it('stays quiet when the setting is off, the check is not due or it fails', async () => {
    const notDue = vi.fn(async () => ({ checked: false, status: { kind: 'available' as const, version: '0.2.0', checkedAt: 0 } }));
    const failing = vi.fn(async () => {
      throw { kind: 'app.update_check', message: 'offline' };
    });
    const off = await launch({}, false);
    const cached = await launch({ checkForUpdates: notDue });
    const failed = await launch({ checkForUpdates: failing });
    await new Promise((resolve) => setTimeout(resolve, 20));

    for (const app of [off, cached, failed]) {
      expect(app.toasts.items).toEqual([]);
    }
    expect(notDue).toHaveBeenCalledWith(false);
    expect(failing).toHaveBeenCalledWith(false);
    expect(off.settings.update).toEqual({ kind: 'off' });
  });
});

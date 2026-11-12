// @vitest-environment jsdom
/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import en from '../i18n/en.json';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import ImportSheet from './ImportSheet.svelte';
import Settings from './Settings.svelte';

// jsdom gives import.meta.url an http scheme, so the path is relative to app/, where vitest runs.
const README = readFileSync('../README.md', 'utf8');

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  delete document.documentElement.dataset.theme;
});

async function openSettings(section: Parameters<AppState['settings']['show']>[0], overrides = {}): Promise<AppState> {
  const { ipc } = fakeIpc(overrides);
  const app = new AppState(ipc, vi.fn());
  await app.openFolder(MOCK_ROOT);
  await app.settings.show(section);
  render(Settings, { settings: app.settings, trust: app.trust, terminal: app.terminal, workspaceName: 'bookshelf' });
  return app;
}

describe('Settings sections', () => {
  it('lists the sections in the order of concept §6.9', async () => {
    await openSettings('general');
    const nav = screen.getByRole('navigation', { name: 'Settings sections' });
    expect(within(nav).getAllByRole('button').map((button) => button.textContent)).toEqual(['General', 'Workspace', 'Network', 'Appearance', 'Terminal', 'Privacy', 'About']);
    expect(within(nav).getByRole('button', { name: 'General' }).getAttribute('aria-current')).toBe('page');
  });

  it('General: offers the languages and stores the launch behaviour', async () => {
    const app = await openSettings('general');
    const languages = within(screen.getByRole('group', { name: 'Language' })).getAllByRole('radio');
    expect(languages.map((radio) => radio.closest('label')?.textContent?.trim())).toEqual(['System', 'English', 'Deutsch']);
    expect((screen.getByRole('radio', { name: 'System' }) as HTMLInputElement).checked).toBe(true);
    await fireEvent.click(screen.getByRole('radio', { name: 'Reopen the last folder' }));
    expect(app.settings.launch).toBe('reopen');
    expect(localStorage.getItem('relay.launch')).toBe('"reopen"');
  });

  it('Appearance: a theme sets the root attribute and is stored', async () => {
    await openSettings('appearance');
    await fireEvent.click(screen.getByRole('radio', { name: 'Dark' }));
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(localStorage.getItem('relay.theme')).toBe('"dark"');
    await fireEvent.click(screen.getByRole('radio', { name: 'System' }));
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

  it('Privacy: states the network promise and clears the history after a confirmation', async () => {
    const clearHistory = vi.fn(async () => {});
    await openSettings('privacy', { clearHistory });
    expect(screen.getByText(/sends no telemetry and makes no network calls on launch/)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Clear history of bookshelf…' }));
    expect(clearHistory).not.toHaveBeenCalled();
    const confirm = screen.getByRole('button', { name: 'Delete history' });
    expect(document.activeElement).toBe(confirm);
    await fireEvent.click(confirm);
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('History cleared.'));
    expect(clearHistory).toHaveBeenCalledOnce();
  });

  it('About: version, baseline, the six commitments of the README and links that never navigate', async () => {
    const app = await openSettings('about');
    const openLink = vi.spyOn(app.settings, 'openLink').mockResolvedValue();
    await waitFor(() => expect(screen.getByText(/Version 0\.1\.0/)).toBeTruthy());
    expect(screen.getByText(/verified against ijhttp 2025\.2/)).toBeTruthy();
    const commitments = within(screen.getByRole('region', { name: 'Trust commitments' })).getAllByRole('listitem');
    expect(commitments).toHaveLength(6);
    for (let n = 1; n <= 6; n++) {
      const title = en[`settings.about.trust.${n}.title` as keyof typeof en];
      expect(README, title).toContain(`**${title}**`);
    }
    const link = screen.getByRole('link', { name: 'Release notes' });
    expect(link.getAttribute('href')).toBe('https://github.com/konradmichalik/relay/releases');
    const click = new MouseEvent('click', { bubbles: true, cancelable: true });
    link.dispatchEvent(click);
    expect(click.defaultPrevented).toBe(true);
    expect(openLink).toHaveBeenCalledWith('changelog');
  });
});

describe('ImportSheet', () => {
  it('passes the command and the file name and shows why the import failed', async () => {
    const onImport = vi.fn(async () => 'Paste a curl command first.');
    render(ImportSheet, { open: true, onClose: vi.fn(), onImport });
    expect(screen.getByRole('dialog', { name: 'Import' })).toBeTruthy();
    await fireEvent.input(screen.getByLabelText('cURL command'), { target: { value: 'curl https://example.test/books' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Create request' }));
    expect(onImport).toHaveBeenCalledWith('curl https://example.test/books', 'imported.http');
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('Paste a curl command first.'));
  });
});

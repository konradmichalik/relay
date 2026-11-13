// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc, UNTRUSTED } from '../state/fakeIpc';
import EmptyFolder from './EmptyFolder.svelte';
import ProductionConfirm from './ProductionConfirm.svelte';
import Settings from './Settings.svelte';
import Tabs from './Tabs.svelte';
import TrustBanner from './TrustBanner.svelte';

afterEach(() => localStorage.clear());

describe('TrustBanner', () => {
  it('lists blocked names and paths with both actions', async () => {
    const onTrust = vi.fn();
    const onNotNow = vi.fn();
    render(TrustBanner, { needs: UNTRUSTED, offered: true, busy: false, onTrust, onNotNow });
    expect(screen.getByRole('heading', { name: 'This folder is not trusted yet' })).toBeTruthy();
    expect(screen.getByText('$env.API_TOKEN')).toBeTruthy();
    expect(screen.getByText('../shared/body.json')).toBeTruthy();
    expect(screen.getByText(/A request was blocked/).textContent).toContain('not trusted. Sending works.');
    await fireEvent.click(screen.getByRole('button', { name: 'Trust this folder' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Not now' }));
    expect(onTrust).toHaveBeenCalledOnce();
    expect(onNotNow).toHaveBeenCalledOnce();
  });
});

describe('Settings', () => {
  it('shows a backend validation error next to the pattern field', async () => {
    const { ipc } = fakeIpc({
      saveWorkspaceSettings: () => Promise.reject({ kind: 'usage.invalid_production_pattern', message: 'Invalid pattern' }),
    });
    const app = new AppState(ipc);
    await app.openFolder(MOCK_ROOT);
    await app.settings.show('workspace');
    render(Settings, { settings: app.settings, trust: app.trust, terminal: app.terminal, workspaceName: 'bookshelf' });
    const input = screen.getByLabelText('Treat as production') as HTMLInputElement;
    expect(input.value).toBe('prod|production|live');
    await fireEvent.input(input, { target: { value: 'prod|(' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('Invalid pattern'));
    expect(input.getAttribute('aria-invalid')).toBe('true');
    expect(input.getAttribute('aria-describedby')).toContain('pattern-error');
  });

  it('revokes trust and switches the text size', async () => {
    const { ipc } = fakeIpc();
    const app = new AppState(ipc);
    await app.openFolder(MOCK_ROOT);
    await app.trust.trust();
    await app.settings.show('workspace');
    render(Settings, { settings: app.settings, trust: app.trust, terminal: app.terminal, workspaceName: 'bookshelf' });
    await fireEvent.click(screen.getByRole('button', { name: 'Revoke trust' }));
    await waitFor(() => expect(app.trust.needs?.trusted).toBe(false));
    await fireEvent.click(screen.getByRole('button', { name: 'Appearance' }));
    await fireEvent.click(screen.getByRole('radio', { name: 'Large' }));
    expect(app.settings.textSize).toBe('large');
    expect(localStorage.getItem('relay.textSize')).toBe('"large"');
  });
});

describe('EmptyFolder', () => {
  it('asks for a name inline and shows why creating failed', async () => {
    const onCreate = vi.fn(async () => 'The file has to stay inside this folder.');
    render(EmptyFolder, { onCreate, onCurl: vi.fn(async () => null), onOpenExample: vi.fn() });
    await fireEvent.click(screen.getByRole('button', { name: 'New file' }));
    const input = screen.getByLabelText('File name') as HTMLInputElement;
    expect(document.activeElement).toBe(input);
    await fireEvent.input(input, { target: { value: '../x' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Create' }));
    expect(onCreate).toHaveBeenCalledWith('../x');
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('The file has to stay inside this folder.'));
  });

  it('passes the pasted command and the name', async () => {
    const onCurl = vi.fn(async () => null);
    render(EmptyFolder, { onCreate: vi.fn(async () => null), onCurl, onOpenExample: vi.fn() });
    await fireEvent.click(screen.getByRole('button', { name: 'Paste cURL' }));
    await fireEvent.input(screen.getByLabelText('cURL command'), { target: { value: 'curl https://example.test' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Create request' }));
    expect(onCurl).toHaveBeenCalledWith('curl https://example.test', 'requests.http');
  });
});

describe('Tabs', () => {
  it('opens the tab context menu from the keyboard with ⇧F10', async () => {
    // jsdom has no ResizeObserver, which `bind:clientWidth` needs.
    vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
    const app = new AppState(new MockIpc({ stepDelayMs: 0 }));
    await app.openFolder(MOCK_ROOT);
    await app.tabs.open(`${MOCK_ROOT}/catalog.http`, false);
    const onCloseOthers = vi.fn();
    render(Tabs, {
      tabs: app.tabs.tabs,
      activePath: app.tabs.activePath,
      allTabsRequest: 0,
      testing: false,
      onActivate: vi.fn(),
      onClose: vi.fn(),
      onCloseOthers,
      onCloseToTheRight: vi.fn(),
      onCopyPath: vi.fn(),
    });
    const tab = screen.getByRole('tab', { name: /catalog\.http/ });
    tab.focus();
    await fireEvent.keyDown(tab, { key: 'F10', shiftKey: true });
    expect(screen.getByRole('menu')).toBeTruthy();
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Close others' }));
    expect(onCloseOthers).toHaveBeenCalledWith(`${MOCK_ROOT}/catalog.http`);
    vi.unstubAllGlobals();
  });
});

describe('ProductionConfirm', () => {
  it('takes the focus and gives it back when it closes', () => {
    const editor = document.createElement('button');
    document.body.append(editor);
    editor.focus();
    const confirmation = { kind: 'send' as const, environment: 'production', path: '/w/a.http', index: 0, method: 'POST', url: '/login' };
    const { unmount } = render(ProductionConfirm, { confirmation, onConfirm: vi.fn(), onCancel: vi.fn() });
    expect(document.activeElement).toBe(screen.getByRole('alertdialog'));
    unmount();
    expect(document.activeElement).toBe(editor);
    editor.remove();
  });
});

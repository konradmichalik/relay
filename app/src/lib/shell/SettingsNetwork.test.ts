// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { NetworkStore } from '../state/network.svelte';
import SettingsNetwork from './SettingsNetwork.svelte';

async function show(ipc = new MockIpc({ stepDelayMs: 0 })): Promise<{ ipc: MockIpc; network: NetworkStore }> {
  const network = new NetworkStore(ipc);
  render(SettingsNetwork, { network });
  await waitFor(() => expect((screen.getByLabelText(/Connect timeout/) as HTMLInputElement).value).toBe('60'));
  return { ipc, network };
}

const input = (label: RegExp | string) => screen.getByLabelText(label) as HTMLInputElement;

describe('Settings › Network', () => {
  it('shows the defaults in seconds, with the unit in the label, and only the supported controls', async () => {
    await show();
    expect(input('Read timeout (seconds)').value).toBe('60');
    expect(input('Maximum redirects').value).toBe('10');
    expect((screen.getByRole('radio', { name: 'Environment variables' }) as HTMLInputElement).checked).toBe(true);
    expect(screen.queryByLabelText('Proxy URL')).toBeNull();
    expect(screen.queryByText(/HTTP\/2/)).toBeNull();
    expect(screen.getByRole('button', { name: 'Save' }).getAttribute('aria-disabled')).toBe('true');
  });

  it('stores changed values in milliseconds', async () => {
    const { ipc } = await show();
    const save = vi.spyOn(ipc, 'saveNetworkSettings');
    await fireEvent.input(input(/Connect timeout/), { target: { value: '2.5' } });
    await fireEvent.input(input('Maximum redirects'), { target: { value: '3' } });
    await fireEvent.click(screen.getByRole('radio', { name: 'No proxy' }));
    const button = screen.getByRole('button', { name: 'Save' });
    button.focus();
    await fireEvent.click(button);

    await waitFor(() => expect(screen.getByRole('status').textContent).toContain('Saved'));
    expect(document.activeElement).toBe(button);
    expect(button.getAttribute('aria-disabled')).toBe('true');
    await fireEvent.click(button);
    expect(save).toHaveBeenCalledOnce();
    expect(save).toHaveBeenCalledWith({ connectTimeoutMs: 2500, readTimeoutMs: 60_000, maxRedirects: 3, proxy: 'none', proxyUrl: '', noProxy: '' });
    expect(await ipc.networkSettings()).toMatchObject({ connectTimeoutMs: 2500, proxy: 'none' });
  });

  it('refuses proxy credentials at the field, linked for screen readers, without saving', async () => {
    const { ipc } = await show();
    const save = vi.spyOn(ipc, 'saveNetworkSettings');
    await fireEvent.click(screen.getByRole('radio', { name: 'Manual' }));
    await fireEvent.input(input('Proxy URL'), { target: { value: 'http://me:secret@proxy.test:3128' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('Credentials are not stored');
    expect(input('Proxy URL').getAttribute('aria-invalid')).toBe('true');
    expect(input('Proxy URL').getAttribute('aria-describedby')?.split(' ')).toContain(alert.id);
    expect(save).not.toHaveBeenCalled();
  });

  it('marks an invalid timeout and shows what the native side refuses at its field', async () => {
    const { ipc } = await show();
    await fireEvent.input(input('Read timeout (seconds)'), { target: { value: '0' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Enter a number of seconds from 0.001 to 86400.');
    expect(input('Read timeout (seconds)').getAttribute('aria-invalid')).toBe('true');

    await fireEvent.input(input('Read timeout (seconds)'), { target: { value: '30' } });
    await fireEvent.click(screen.getByRole('radio', { name: 'Manual' }));
    await fireEvent.input(input('Proxy URL'), { target: { value: 'socks5://proxy.test:1080' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect((await screen.findByRole('alert')).textContent).toContain('only http:// proxies');
    expect(input('Proxy URL').getAttribute('aria-invalid')).toBe('true');
    expect((await ipc.networkSettings()).readTimeoutMs).toBe(60_000);
  });
});

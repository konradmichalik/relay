import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { NetworkStore } from './network.svelte';

describe('NetworkStore', () => {
  it('refuses a kept proxy URL with credentials in every mode, since it is stored anyway', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const save = vi.spyOn(ipc, 'saveNetworkSettings');
    const network = new NetworkStore(ipc);
    await network.load();
    network.proxyUrl = 'http://me:secret@proxy.test:3128';
    network.proxy = 'environment';

    expect(await network.save()).toBe(false);
    expect(network.error?.field).toBe('proxyUrl');
    expect(save).not.toHaveBeenCalled();
  });
});

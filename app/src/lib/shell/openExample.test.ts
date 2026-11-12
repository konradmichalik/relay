// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { TerminalStore } from '../state/terminal.svelte';
import EmptyFolder from './EmptyFolder.svelte';
import Welcome from './Welcome.svelte';

describe('Open example', () => {
  it('is offered in an empty folder', async () => {
    const onOpenExample = vi.fn();
    render(EmptyFolder, { onCreate: vi.fn(), onCurl: vi.fn(), onOpenExample });
    await fireEvent.click(screen.getByRole('button', { name: 'Open example' }));
    expect(onOpenExample).toHaveBeenCalled();
  });

  it('is offered on the welcome screen', async () => {
    const onOpenExample = vi.fn();
    const terminal = new TerminalStore(new MockIpc({ stepDelayMs: 0 }));
    render(Welcome, { recent: [], terminal, onOpen: vi.fn(), onOpenRecent: vi.fn(), onOpenExample });
    await fireEvent.click(screen.getByRole('button', { name: 'Open example' }));
    expect(onOpenExample).toHaveBeenCalled();
  });
});

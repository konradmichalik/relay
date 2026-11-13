// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { SpecStore } from '../state/spec.svelte';
import SettingsSpecs from './SettingsSpecs.svelte';

async function setup() {
  const specs = new SpecStore(new MockIpc({ stepDelayMs: 0 }));
  await specs.open();
  const askServer = vi.fn(async () => {});
  render(SettingsSpecs, { specs, askServer });
  return { specs, askServer };
}

describe('Settings › Workspace › API specs', () => {
  it('lists the specs of the folder, an unreadable one with file, line and message', async () => {
    await setup();
    const items = screen.getAllByRole('listitem');
    expect(items.map((item) => item.querySelector('.name')?.textContent)).toEqual(['Bookshelf API', 'Bookshelf legacy API', 'docs/broken.openapi.yaml']);
    expect(items[0].textContent).toContain('OpenAPI 3.1 · 12 operations');
    expect(items[2].textContent).toContain('Cannot be read: docs/broken.openapi.yaml:12 · expected a mapping value after "summary"');
  });

  it('loads a remote spec by URL, shows its date and keeps unreachable ones out with the error', async () => {
    await setup();
    const field = screen.getByLabelText('Spec by URL');
    await fireEvent.input(field, { target: { value: 'https://unreachable.example/openapi.json' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Load' }));
    expect((await screen.findByRole('alert')).textContent).toContain('connection refused');

    await fireEvent.input(field, { target: { value: 'https://bookshelf.example/openapi.json' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Load' }));
    expect((await screen.findByRole('status')).textContent).toBe('Loaded Bookshelf status API');
    const remote = await waitFor(() => screen.getByText('Bookshelf status API').closest('li') as HTMLElement);
    expect(remote.textContent).toMatch(/Loaded \w/);
    await fireEvent.click(within(remote).getByRole('button', { name: 'Remove https://bookshelf.example/openapi.json' }));
    await waitFor(() => expect(screen.queryByText('Bookshelf status API')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(field));
  });

  it('keeps buttons focusable while a request runs and ignores presses meanwhile', async () => {
    const { specs, askServer } = await setup();
    const ask = screen.getByRole('button', { name: 'Ask the server' });
    ask.focus();
    specs.busy = true;
    await waitFor(() => expect(ask.getAttribute('aria-disabled')).toBe('true'));
    expect(document.activeElement).toBe(ask);
    await fireEvent.click(ask);
    expect(askServer).not.toHaveBeenCalled();
  });

  it('asks the server only when the button is pressed', async () => {
    const { askServer } = await setup();
    expect(askServer).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Ask the server' }));
    expect(askServer).toHaveBeenCalledOnce();
  });
});

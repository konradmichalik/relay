// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import SpecPanel from './SpecPanel.svelte';

afterEach(() => {
  localStorage.clear();
  document.body.innerHTML = '';
});

async function setup(specId = 'api/openapi.yaml') {
  const app = new AppState(fakeIpc().ipc);
  await app.openFolder(MOCK_ROOT);
  app.workspace.selectEnvironment('local');
  app.showSpec(specId);
  const onBack = vi.fn();
  render(SpecPanel, { app, onBack });
  return { app, onBack };
}

const rowOf = (name: RegExp) => screen.getByRole('button', { name });

describe('SpecPanel list', () => {
  it('shows the title of the spec and its operations with method, path and summary', async () => {
    await setup();
    expect(screen.getByRole('heading', { name: 'Bookshelf API' })).toBeTruthy();
    const login = rowOf(/POST \/auth\/login/);
    expect(login.textContent).toContain('Log in');
    expect(screen.getAllByRole('listitem').length).toBe(12);
  });

  it('narrows the list with the search, by path, summary or method', async () => {
    await setup();
    await fireEvent.input(screen.getByRole('searchbox', { name: 'Search operations' }), { target: { value: 'loan' } });
    expect(screen.getAllByRole('listitem').map((li) => li.textContent?.includes('/loans/'))).toEqual([true]);
    await fireEvent.input(screen.getByRole('searchbox', { name: 'Search operations' }), { target: { value: 'zzz' } });
    expect(screen.getByText('No operation matches.')).toBeTruthy();
  });

  it('marks the operations no request reaches yet, and only those', async () => {
    const { app } = await setup();
    const lonely = app.specs.endpoints.filter((endpoint) => endpoint.specId === 'api/openapi.yaml' && ['/health', '/shelves'].includes(endpoint.path));
    app.specs.coverage = { covered: 10, total: 12, uncovered: lonely };

    await waitFor(() => expect(screen.getAllByText('no request yet')).toHaveLength(2));
    const marked = screen.getAllByRole('listitem').filter((li) => li.textContent?.includes('no request yet'));
    expect(marked.map((li) => li.textContent?.match(/\/(health|shelves)/)?.[0])).toEqual(['/health', '/shelves']);
  });

  it('goes back to the response with the button, and to the settings of the specs with the gear', async () => {
    const { app, onBack } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Back to the response' }));
    expect(onBack).toHaveBeenCalledOnce();
    await fireEvent.click(screen.getByRole('button', { name: 'API spec settings' }));
    await waitFor(() => expect(app.settings.open).toBe(true));
  });
});

describe('SpecPanel details', () => {
  it('opens the docs of an operation under the list and returns to the list', async () => {
    const { app } = await setup();
    await fireEvent.click(rowOf(/POST \/auth\/login/));
    expect(app.specs.screen?.selected).toEqual({ specId: 'api/openapi.yaml', method: 'POST', path: '/auth/login' });
    await screen.findByRole('heading', { name: /POST\s*\/auth\/login/ });
    expect(screen.getByRole('heading', { name: /^Request body/ })).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'All operations' }));
    expect(app.specs.screen?.selected).toBeNull();
    expect(within(screen.getByRole('list')).getAllByRole('listitem').length).toBe(12);
  });

  it('creates a request for the operation in the active file', async () => {
    const { app } = await setup();
    const create = vi.spyOn(app, 'createRequest').mockResolvedValue();
    await fireEvent.click(rowOf(/GET \/health/));
    await screen.findByRole('heading', { name: /GET\s*\/health/ });
    await fireEvent.click(screen.getByRole('button', { name: 'Create request' }));
    expect(create).toHaveBeenCalledWith(expect.objectContaining({ method: 'GET', path: '/health' }));
  });
});

describe('SpecPanel keyboard and focus', () => {
  it('clears the search with ⎋ first and leaves the screen to the next ⎋', async () => {
    const { onBack } = await setup();
    const search = screen.getByRole('searchbox', { name: 'Search operations' }) as HTMLInputElement;
    await fireEvent.input(search, { target: { value: 'loan' } });

    const first = await fireEvent.keyDown(search, { key: 'Escape' });
    expect(first).toBe(false);
    expect(search.value).toBe('');

    const second = await fireEvent.keyDown(search, { key: 'Escape' });
    expect(second).toBe(true);
    expect(onBack).not.toHaveBeenCalled();
  });

  it('steps from the docs back to the list with ⎋, like the "All operations" button', async () => {
    const { app } = await setup();
    await fireEvent.click(rowOf(/POST \/auth\/login/));
    await screen.findByRole('heading', { name: /POST\s*\/auth\/login/ });

    const prevented = !(await fireEvent.keyDown(screen.getByRole('region', { name: 'API spec' }), { key: 'Escape' }));

    expect(prevented).toBe(true);
    expect(app.specs.screen?.selected).toBeNull();
  });

  it('puts the focus back on the operation that was open when the list returns', async () => {
    await setup();
    await fireEvent.click(rowOf(/POST \/auth\/login/));
    await screen.findByRole('heading', { name: /POST\s*\/auth\/login/ });

    await fireEvent.click(screen.getByRole('button', { name: 'All operations' }));

    await waitFor(() => expect(document.activeElement?.textContent).toContain('/auth/login'));
  });

  it('says that no operation matches in a live region', async () => {
    await setup();
    await fireEvent.input(screen.getByRole('searchbox', { name: 'Search operations' }), { target: { value: 'zzz' } });
    expect(screen.getByRole('status').textContent).toBe('No operation matches.');
  });
});

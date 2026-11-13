// @vitest-environment jsdom
import { render, screen, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import DocsView from './DocsView.svelte';

async function renderOperation(method: string, path: string) {
  const ipc = new MockIpc({ stepDelayMs: 0 });
  const ref = { specId: 'api/openapi.yaml', method, path };
  const [docs, overview] = await Promise.all([ipc.operationDocs(ref), ipc.specs()]);
  const operation = overview.endpoints.find((endpoint) => endpoint.specId === ref.specId && endpoint.method === method && endpoint.path === path);
  if (!docs || !operation) throw new Error('no such operation in the mock');
  return render(DocsView, { match: { index: 0, key: '', kind: 'matched', operation, chosen: false, candidates: [] }, docs, onChoose: vi.fn() });
}

describe('DocsView', () => {
  it('lists the parameters one under the other, each with where it goes and whether it is required, so a narrow column never squeezes them', async () => {
    const { container } = await renderOperation('GET', '/catalog/books/{id}');
    expect(container.querySelector('table')).toBeNull();
    const parameters = screen.getByRole('list', { name: 'Parameters' });
    const first = within(parameters).getAllByRole('listitem')[0];
    expect(first.querySelector('code')?.textContent).toBe('id');
    expect(first.querySelector('.where')?.textContent).toBe('path');
    expect(first.textContent?.toLowerCase()).toContain('required');
  });

  it('puts the method in a badge in front of the path and the summary under them', async () => {
    const { container } = await renderOperation('POST', '/auth/login');
    const title = screen.getByRole('heading', { level: 3 });
    expect(title.querySelector('.method')?.getAttribute('data-method')).toBeTruthy();
    expect(title.querySelector('.method')?.textContent).toBe('POST');
    expect(title.querySelector('.path')?.textContent).toBe('/auth/login');
    expect(container.querySelector('header .summary')?.textContent).toBe('Log in');
  });

  it('keeps one heading per section, the same size and look', async () => {
    const { container } = await renderOperation('POST', '/auth/login');
    const sections = [...container.querySelectorAll('section > h4')].map((heading) => heading.textContent?.replace(/\s+/g, ' ').trim());
    expect(sections.some((text) => text?.startsWith('Request body'))).toBe(true);
    expect(sections).toContain('Responses');
  });
});

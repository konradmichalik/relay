// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { SchemaResult } from '../ipc/contract';
import SchemaLine from './SchemaLine.svelte';

const BOOK = { method: 'GET', path: '/catalog/books/{bookId}', operationId: 'getBook' };

function schema(patch: Partial<SchemaResult>): SchemaResult {
  return {
    status: 'matches',
    matchedOperation: BOOK,
    response: '200',
    schemaName: 'Book',
    mediaType: 'application/json',
    deviations: [],
    moreDeviations: 0,
    note: null,
    ...patch,
  };
}

const deviation = (path: string, expected: string, actual: string) => ({
  path,
  pointer: `/${path}`,
  keyword: 'type',
  expected,
  actual,
  message: `${path}: expected ${expected}, got ${actual}`,
});

describe('SchemaLine', () => {
  it('names the response and schema a matching body was checked against', () => {
    render(SchemaLine, { schema: schema({}), status: 200 });
    expect(screen.getByText('Response matches 200 Book')).toBeTruthy();
    expect(screen.getByText('· GET /catalog/books/{bookId}')).toBeTruthy();
  });

  it('counts deviations and lists their paths when opened', async () => {
    const result = schema({
      status: 'deviates',
      deviations: [deviation('user.groups', 'array<string>', 'string "admin"')],
      moreDeviations: 2,
    });
    render(SchemaLine, { schema: result, status: 200 });

    const toggle = screen.getByRole('button', { name: /3 schema deviations/ });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.click(toggle);

    expect(screen.getByText('user.groups').tagName).toBe('CODE');
    expect(screen.getByText('expected array<string>, got string "admin"', { exact: false })).toBeTruthy();
    expect(screen.getByText('2 more')).toBeTruthy();
  });

  it('jumps from a deviation to its field in the body', async () => {
    const onReveal = vi.fn();
    render(SchemaLine, {
      schema: schema({ status: 'deviates', deviations: [deviation('user.groups', 'array<string>', 'string "admin"')] }),
      status: 200,
      onReveal,
    });
    await fireEvent.click(screen.getByRole('button', { name: /1 schema deviation/ }));

    await fireEvent.click(screen.getByRole('button', { name: /Show user\.groups in the body/ }));
    expect(onReveal).toHaveBeenCalledWith('/user.groups');
  });

  it('flags an undocumented status without offering a check', () => {
    const note = 'status 500 is not documented for GET /catalog/books (documented: 200)';
    render(SchemaLine, { schema: schema({ status: 'undocumentedStatus', response: null, schemaName: null, note }), status: 500, onInsertCheck: vi.fn() });

    expect(screen.getByText('Status 500 is not documented in the spec')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Insert as client.test' })).toBeNull();
  });

  it('offers to insert the check for documented responses', async () => {
    const onInsertCheck = vi.fn();
    render(SchemaLine, { schema: schema({}), status: 200, onInsertCheck });

    await fireEvent.click(screen.getByRole('button', { name: 'Insert as client.test' }));
    expect(onInsertCheck).toHaveBeenCalledOnce();
  });

  it('shows nothing for requests outside the spec', () => {
    const { container } = render(SchemaLine, { schema: schema({ status: 'notInSpec', matchedOperation: null }), status: 200 });
    expect(container.querySelector('section')).toBeNull();
  });
});

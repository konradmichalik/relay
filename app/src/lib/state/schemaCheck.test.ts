import { describe, expect, it, vi } from 'vitest';
import type { Ipc, RequestOutline, RequestResult, SchemaCheckRequest } from '../ipc/contract';
import { schemaCheckRequest } from './schemaCheck';

const outline = (index: number, key: string): RequestOutline => ({
  index,
  key,
  name: key.startsWith('#') ? null : key,
  method: 'GET',
  url: '{{host}}/catalog/books/b-1',
  line: index * 3,
  span: { start: 0, end: 1 },
  status: 'complete',
});

const result = (id: string, schema: RequestResult['schema']): RequestResult => ({
  id,
  file: 'catalog.http',
  line: 6,
  name: 'Book',
  request: { method: 'GET', url: 'http://localhost/catalog/books/b-1' },
  response: { status: 200, durationMs: 1, sizeBytes: 2 },
  checks: [],
  globalsSet: [],
  warnings: [],
  error: null,
  schema,
});

const SCHEMA = {
  status: 'deviates' as const,
  matchedOperation: { method: 'GET', path: '/catalog/books/{bookId}', operationId: 'getBook' },
  response: '200',
  schemaName: 'Book',
  mediaType: 'application/json',
  deviations: [],
  moreDeviations: 0,
  note: null,
};

describe('schemaCheckRequest', () => {
  it('addresses the request the result belongs to', () => {
    const request = schemaCheckRequest('/w/catalog.http', 'text', [outline(1, '#1'), outline(2, 'Book')], result('catalog.http#Book', SCHEMA), 200);

    expect(request).toEqual<SchemaCheckRequest>({
      path: '/w/catalog.http',
      text: 'text',
      index: 2,
      method: 'GET',
      operationPath: '/catalog/books/{bookId}',
      status: 200,
    });
  });

  it('names the spec the request matched, so a workspace with several specs checks the right one', () => {
    const request = schemaCheckRequest('/w/catalog.http', 'text', [outline(2, 'Book')], result('catalog.http#Book', SCHEMA), 200, 'docs/b.yaml');
    expect(request?.specId).toBe('docs/b.yaml');
  });

  it('needs a matched operation and a request that still exists', () => {
    const outlines = [outline(1, '#1')];
    expect(schemaCheckRequest('/w/a.http', 't', outlines, result('catalog.http#Book', SCHEMA), 200)).toBeNull();
    expect(schemaCheckRequest('/w/a.http', 't', outlines, result('catalog.http#1', null), 200)).toBeNull();
  });

  it('is sent through the mock, which appends a client.test', async () => {
    const { MockIpc } = await import('../ipc/mock');
    const ipc: Ipc = new MockIpc({ stepDelayMs: 0 });
    const spy = vi.spyOn(ipc, 'insertSchemaCheck');
    const edit = await ipc.insertSchemaCheck({
      path: '/w/a.http',
      text: 'GET {{host}}/a\n\n### Book\nGET {{host}}/books/1\n',
      index: 2,
      method: 'GET',
      operationPath: '/books/{id}',
      status: 200,
    });

    expect(spy).toHaveBeenCalledOnce();
    expect(edit.text).toBe(
      'GET {{host}}/a\n\n### Book\nGET {{host}}/books/1\n\n> {%\n    client.test("GET /books/{id} returns 200", function () {\n        client.assert(response.status === 200, "Expected status 200, got " + response.status);\n    });\n%}\n',
    );
  });
});

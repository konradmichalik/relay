// Spec checks in the IPC mock: a made-up books API, so every state of the schema line can be seen
// in the browser. `/books/<id>` deviates, `/books` matches, a 404 on either is undocumented.
import { mockRequests } from './mock-outline';
import type { SchemaCheckEdit, SchemaCheckRequest, SchemaResult } from './specCheck';

const BOOK = { method: 'GET', path: '/books/{id}', operationId: 'getBook' };
const BOOKS = { method: 'GET', path: '/books', operationId: 'listBooks' };

function result(patch: Partial<SchemaResult>): SchemaResult {
  return {
    status: 'matches',
    matchedOperation: null,
    response: null,
    schemaName: null,
    mediaType: 'application/json',
    deviations: [],
    moreDeviations: 0,
    note: null,
    ...patch,
  };
}

/** The `schema` of a mock result; `null` for URLs outside the mock spec. */
export function mockSchema(method: string, url: string, status: number): SchemaResult | null {
  const path = new URL(url).pathname;
  const operation = /\/books\/[^/]+$/.test(path) ? BOOK : /\/books$/.test(path) ? BOOKS : null;
  if (!operation || method !== 'GET') {
    return null;
  }
  if (status !== 200) {
    const note = `status ${status} is not documented for ${operation.method} ${operation.path} (documented: 200)`;
    return result({ status: 'undocumentedStatus', matchedOperation: operation, mediaType: null, note });
  }
  if (operation === BOOKS) {
    return result({ matchedOperation: operation, response: '200', schemaName: 'Book[]' });
  }
  return result({
    status: 'deviates',
    matchedOperation: operation,
    response: '200',
    schemaName: 'Book',
    deviations: [
      { path: 'title', pointer: '/title', keyword: 'required', expected: 'required field', actual: 'missing', message: 'title: expected required field, got missing' },
      { path: 'status', pointer: '/status', keyword: 'type', expected: 'string', actual: 'integer 200', message: 'status: expected string, got integer 200' },
    ],
  });
}

/** Appends a `client.test` to the request at `index`, as the core does for the real spec. */
export function mockInsertSchemaCheck(request: SchemaCheckRequest): SchemaCheckEdit {
  const target = mockRequests(request.text).requests[request.index - 1];
  if (target === undefined) {
    throw { kind: 'usage.unknown_request', message: `no request #${request.index}` };
  }
  const script = [
    '> {%',
    `    client.test("${request.method} ${request.operationPath} returns ${request.status}", function () {`,
    `        client.assert(response.status === ${request.status}, "Expected status ${request.status}, got " + response.status);`,
    '    });',
    '%}',
  ].join('\n');
  const [first, end] = target.lines;
  const lines = request.text.split('\n');
  const block = lines.slice(first, end).join('\n');
  const trimmed = block.replace(/\s+$/, '');
  const rest = block.slice(trimmed.length);
  lines.splice(first, end - first, `${trimmed}\n\n${script}${rest || '\n'}`);
  return { text: lines.join('\n') };
}

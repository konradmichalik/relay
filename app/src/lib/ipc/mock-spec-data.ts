// Synthetic specs for the mock bookshelf workspace (invented domain, like `fixtures/`): an OpenAPI
// 3.1 spec that documents most requests, a Swagger 2.0 spec that overlaps it (ambiguous matches)
// and a broken file for the status bar notice. Schemas are in the bundled form the core returns.
import type { JsonSchema, OperationDocs, SpecMediaType, SpecParameter, SpecResponse, SpecSummary } from './spec-contract';

export const MOCK_SPEC_ID = 'api/openapi.yaml';
export const MOCK_LEGACY_SPEC_ID = 'legacy/swagger.json';
export const MOCK_BROKEN_SPEC_ID = 'docs/broken.openapi.yaml';

const DEFS: Record<string, JsonSchema> = {
  Book: {
    type: 'object',
    description: 'A book in the catalog.',
    required: ['id', 'title', 'author'],
    properties: {
      id: { type: 'integer', format: 'int64', description: 'Stable catalog number.' },
      title: { type: 'string', description: 'Title as printed on the cover.' },
      author: { type: 'string', description: 'Full name of the first author.' },
      year: { type: 'integer', description: 'Year of first publication.' },
      genre: { $ref: '#/$defs/Genre' },
      tags: { type: 'array', items: { type: 'string' }, description: 'Free keywords set by librarians.' },
      shelf: { anyOf: [{ $ref: '#/$defs/Shelf' }, { type: 'null' }], description: 'The shelf the book stands on, if any.' },
    },
  },
  BookList: {
    type: 'object',
    required: ['items', 'total'],
    properties: {
      items: { type: 'array', items: { $ref: '#/$defs/Book' }, description: 'One page of books.' },
      total: { type: 'integer', description: 'Number of books matching the query.' },
    },
  },
  Genre: { type: 'string', enum: ['fiction', 'poetry', 'history', 'science'], description: 'Catalog section.' },
  Shelf: {
    type: 'object',
    required: ['id', 'name'],
    properties: {
      id: { type: 'integer' },
      name: { type: 'string', description: 'Shown in the reading app.' },
      visibility: { type: 'string', enum: ['private', 'public'], default: 'private' },
      books: { type: 'array', items: { $ref: '#/$defs/Book' } },
    },
  },
  NewShelf: {
    type: 'object',
    required: ['name'],
    properties: {
      name: { type: 'string', description: 'Shown in the reading app.', minLength: 1 },
      visibility: { type: 'string', enum: ['private', 'public'], default: 'private' },
    },
  },
  LoginRequest: {
    type: 'object',
    required: ['user', 'password'],
    properties: {
      user: { type: 'string', description: 'Reader name or e-mail address.' },
      password: { type: 'string', format: 'password' },
      remember: { type: 'boolean', description: 'Keep the session for 30 days.' },
    },
  },
  LoginResponse: {
    type: 'object',
    required: ['token'],
    properties: {
      token: { type: 'string', description: 'Bearer token for the Authorization header.' },
      expiresIn: { type: 'integer', description: 'Seconds until the token expires.' },
    },
  },
  Account: {
    type: 'object',
    required: ['id', 'name', 'role'],
    properties: {
      id: { type: 'integer' },
      name: { type: 'string' },
      role: { type: 'string', enum: ['reader', 'librarian', 'admin'] },
    },
  },
  Error: {
    type: 'object',
    required: ['code', 'message'],
    properties: {
      code: { type: 'string', description: 'Stable error code.' },
      message: { type: 'string', description: 'Human readable, English.' },
    },
  },
};

/** A schema in the bundled form: the reference plus every definition it may reach. */
function bundled(schema: JsonSchema): JsonSchema {
  return { ...schema, $defs: DEFS };
}

function json(name: string | null, schema: JsonSchema, examples: SpecMediaType['examples'] = []): SpecMediaType {
  return { mediaType: 'application/json', schema: bundled(schema), schemaName: name, examples };
}

const ref = (name: string): JsonSchema => ({ $ref: `#/$defs/${name}` });

function response(status: string, description: string, content: SpecMediaType[] = []): SpecResponse {
  return { status, description, content };
}

const errorResponse = (status: string, description: string) => response(status, description, [json('Error', ref('Error'))]);

function parameter(name: string, location: SpecParameter['in'], schema: JsonSchema, description: string | null, required = location === 'path'): SpecParameter {
  return {
    name,
    in: location,
    required,
    deprecated: false,
    description,
    schema: bundled(schema),
    enum: Array.isArray(schema.enum) ? schema.enum : [],
    examples: [],
  };
}

type MockOperation = Omit<OperationDocs, 'specId' | 'specTitle'>;

function operation(method: string, path: string, summary: string, line: number, rest: Partial<MockOperation> = {}): MockOperation {
  return {
    method,
    path,
    summary,
    operationId: null,
    deprecated: false,
    description: null,
    tags: [],
    parameters: [],
    requestBody: null,
    responses: [],
    location: { file: MOCK_SPEC_ID, line },
    ...rest,
  };
}

const MAIN_OPERATIONS: MockOperation[] = [
  operation('GET', '/health', 'Health check', 14, {
    operationId: 'health',
    tags: ['system'],
    responses: [response('200', 'The service is up.', [json(null, { type: 'object', properties: { status: { type: 'string', enum: ['ok', 'degraded'] } } })])],
  }),
  operation('POST', '/auth/login', 'Log in', 27, {
    operationId: 'login',
    tags: ['auth'],
    description: 'Exchanges reader credentials for a bearer token. Tokens expire after one hour unless `remember` is set.',
    requestBody: {
      required: true,
      description: null,
      content: [json('LoginRequest', ref('LoginRequest'), [{ name: 'reader', summary: 'A reader account', value: { user: 'reader', password: 'secret' } }])],
    },
    responses: [
      response('200', 'Logged in.', [json('LoginResponse', ref('LoginResponse'), [{ name: null, summary: null, value: { token: 'eyJhbGciOi…', expiresIn: 3600 } }])]),
      errorResponse('401', 'Wrong user or password.'),
    ],
  }),
  operation('GET', '/account', 'Current account', 58, {
    operationId: 'currentAccount',
    tags: ['auth'],
    parameters: [parameter('Authorization', 'header', { type: 'string' }, 'Bearer token from POST /auth/login.', true)],
    responses: [response('200', 'The account of the token.', [json('Account', ref('Account'))]), errorResponse('401', 'Missing or expired token.')],
  }),
  operation('GET', '/catalog', 'Catalog overview', 76, {
    tags: ['catalog'],
    responses: [response('200', 'Sections and counts.', [json(null, { type: 'object', properties: { sections: { type: 'array', items: ref('Genre') }, books: { type: 'integer' } } })])],
  }),
  operation('GET', '/catalog/books', 'List books', 92, {
    operationId: 'listBooks',
    tags: ['catalog'],
    description: 'Books of the catalog, newest first. Combine `genre` and `sort` to browse a section.',
    parameters: [
      parameter('limit', 'query', { type: 'integer', minimum: 1, maximum: 100, default: 20 }, 'Page size.'),
      parameter('sort', 'query', { type: 'string', enum: ['title', 'author', 'year'] }, 'Sort order.'),
      parameter('genre', 'query', ref('Genre'), 'Only books of this section.'),
    ],
    responses: [response('200', 'One page of books.', [json('BookList', ref('BookList'))])],
  }),
  operation('GET', '/catalog/books/{id}', 'Get a book', 131, {
    operationId: 'getBook',
    tags: ['catalog'],
    parameters: [parameter('id', 'path', { type: 'integer' }, 'Catalog number.')],
    responses: [response('200', 'The book.', [json('Book', ref('Book'))]), errorResponse('404', 'No book with this number.')],
  }),
  operation('GET', '/catalog/books/{id}/cover.png', 'Cover image', 152, {
    tags: ['catalog'],
    parameters: [parameter('id', 'path', { type: 'integer' }, 'Catalog number.')],
    responses: [response('200', 'PNG, 300 px wide.', [{ mediaType: 'image/png', schema: null, schemaName: null, examples: [] }])],
  }),
  operation('POST', '/shelves', 'Create a shelf', 168, {
    operationId: 'createShelf',
    tags: ['shelves'],
    requestBody: { required: true, description: 'The new shelf; books are added later.', content: [json('NewShelf', ref('NewShelf'))] },
    responses: [response('201', 'Created.', [json('Shelf', ref('Shelf'))]), errorResponse('409', 'A shelf with this name exists.')],
  }),
  operation('GET', '/admin/stats', 'Usage statistics', 190, {
    tags: ['admin'],
    responses: [response('200', 'Counters since midnight.', [json(null, { type: 'object', additionalProperties: { type: 'integer' } })])],
  }),
  operation('POST', '/admin/import', 'Import shelves', 201, { tags: ['admin'], responses: [response('202', 'Import queued.')] }),
  operation('DELETE', '/loans/{loanId}', 'Return a loan', 212, {
    tags: ['loans'],
    parameters: [parameter('loanId', 'path', { type: 'integer' }, null)],
    responses: [response('204', 'Returned.')],
  }),
  operation('POST', '/session', 'Start a session', 224, { deprecated: true, tags: ['auth'], description: 'Use POST /auth/login instead.', responses: [response('200', 'Session started.')] }),
];

const LEGACY_OPERATIONS: MockOperation[] = [
  operation('DELETE', '/loans/{id}', 'Cancel a loan', 31, { location: { file: MOCK_LEGACY_SPEC_ID, line: 31 }, responses: [response('200', 'Cancelled.')] }),
  operation('POST', '/session', 'Open a session', 12, { location: { file: MOCK_LEGACY_SPEC_ID, line: 12 }, responses: [response('200', 'Session opened.')] }),
];

export interface MockSpec {
  summary: SpecSummary;
  operations: OperationDocs[];
}

function withSpec(id: string, title: string, operations: MockOperation[]): OperationDocs[] {
  return operations.map((op) => ({ ...op, specId: id, specTitle: title }));
}

export function mockSpecs(root: string): MockSpec[] {
  const file = (relative: string) => ({ kind: 'file' as const, path: `${root}/${relative}`, relative });
  return [
    {
      summary: {
        id: MOCK_SPEC_ID,
        source: file(MOCK_SPEC_ID),
        state: 'ready',
        title: 'Bookshelf API',
        version: 'openApi31',
        apiVersion: '1.4.0',
        operationCount: MAIN_OPERATIONS.length,
        problems: [],
      },
      operations: withSpec(MOCK_SPEC_ID, 'Bookshelf API', MAIN_OPERATIONS),
    },
    {
      summary: {
        id: MOCK_LEGACY_SPEC_ID,
        source: file(MOCK_LEGACY_SPEC_ID),
        state: 'ready',
        title: 'Bookshelf legacy API',
        version: 'swagger2',
        apiVersion: '0.9',
        operationCount: LEGACY_OPERATIONS.length,
        problems: [],
      },
      operations: withSpec(MOCK_LEGACY_SPEC_ID, 'Bookshelf legacy API', LEGACY_OPERATIONS),
    },
    {
      summary: {
        id: MOCK_BROKEN_SPEC_ID,
        source: file(MOCK_BROKEN_SPEC_ID),
        state: 'invalid',
        title: null,
        version: null,
        apiVersion: null,
        operationCount: 0,
        problems: [
          { code: 'spec.invalid_syntax', severity: 'error', message: 'expected a mapping value after "summary"', file: MOCK_BROKEN_SPEC_ID, line: 12, column: 5 },
        ],
      },
      operations: [],
    },
  ];
}

/** What a remote spec fetched by the mock contains: one endpoint, so the merge is visible. */
export function mockRemoteSpec(url: string, loadedAt: number): MockSpec {
  const op = operation('GET', '/status', 'Server status', 8, { location: { file: url, line: 8 }, responses: [response('200', 'Up.')] });
  return {
    summary: {
      id: url,
      source: { kind: 'remote', url, loadedAt },
      state: 'ready',
      title: 'Bookshelf status API',
      version: 'openApi30',
      apiVersion: '1.0',
      operationCount: 1,
      problems: [],
    },
    operations: withSpec(url, 'Bookshelf status API', [op]),
  };
}

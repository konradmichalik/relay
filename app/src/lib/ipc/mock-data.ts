// Synthetic workspace for the in-memory IPC mock (browser dev server and tests). Invented domain,
// like `fixtures/`; no file here may come from a client project.

export const MOCK_ROOT = '/mock/bookshelf';

/** Files relative to `MOCK_ROOT`. */
export const MOCK_FILES: Record<string, string> = {
  'auth.http': `# Authentication for the Bookshelf API (invented domain).
GET {{host}}/health

### Log in as a reader
# Sets the global "token".
POST {{host}}/auth/login
Content-Type: application/json

{
  "user": "reader",
  "password": "{{password}}"
}

> {%
    client.global.set("token", response.body.token);
    client.test("Login returns a token", function () {
        client.assert(response.body.token !== undefined, "token missing");
    });
%}

### Current account
# @no-log
GET {{host}}/account
Authorization: Bearer {{token}}
`,
  'catalog.http': `# Catalog of the Bookshelf API.
GET {{host}}/catalog

### List books
GET {{host}}/catalog/books?limit=2

> {%
    client.test("Book list asks for two entries", function () {
        client.assert(response.status === 200, "status should be 200");
    });
%}

### Cover image
GET {{host}}/catalog/books/1/cover.png

### Missing book
# The mock answers 404, so the check fails.
GET {{host}}/catalog/books/missing

> {%
    client.test("Book exists", function () {
        client.assert(response.status === 200, "expected 200");
    });
%}
`,
  'shelves/shelves.http': `# Shelves of the Bookshelf API.
### Create a shelf
POST {{host}}/shelves
Content-Type: application/json

{"name": "evening-reading"}

### Unreachable mirror
# The mock refuses the connection, like a stopped DDEV project.
GET http://localhost:9/unreachable
`,
};

/** Environment values per name; `production` lacks `password` to show the missing-variable state. */
export const MOCK_ENVIRONMENTS: Record<string, Record<string, string>> = {
  local: { host: 'http://localhost:8787', password: 'local-secret' },
  staging: { host: 'https://staging.bookshelf.example', password: 'staging-secret' },
  production: { host: 'https://bookshelf.example' },
};

export const MOCK_PRODUCTION_PATTERN = /(^|[^a-z0-9])(prod|production|live)([^a-z0-9]|$)/i;

export const MOCK_UNPROTECTED_PRIVATE_ENV_FILES = [`${MOCK_ROOT}/shelves/http-client.private.env.json`];

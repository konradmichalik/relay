// Synthetic workspace for the in-memory IPC mock (browser dev server and tests). Invented domain,
// like `fixtures/`; no file here may come from a client project.
import type { AppInfo, EnvFile, NetworkSettings } from './contract';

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
  'admin.http': `# Admin endpoints; the token comes from the shell environment, so the folder needs trust.
### Statistics
GET {{host}}/admin/stats
Authorization: Bearer {{$env.API_TOKEN}}

### Import shelves
POST {{host}}/admin/import
Content-Type: application/json

< ../shared/body.json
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
  'imported/rest-client.http': `# Written for the VS Code REST Client; relay shows what does not port.
# @name login
POST {{host}}/session
Content-Type: application/json

{"user": "reader"}

###
# @note
DELETE {{host}}/loans/7
Authorization: Bearer {{login.response.body.$.token}}
X-Request-Id: {{$guid}}
`,
};

/** `http-client.env.json` of the mock workspace. */
export const MOCK_PUBLIC_ENV: Record<string, Record<string, string>> = {
  local: { host: 'http://127.0.0.1:8787' },
  staging: { host: 'https://staging.bookshelf.example' },
  production: { host: 'https://bookshelf.example' },
};

/** `http-client.private.env.json`; its `host` overrides the public one in `local`. */
export const MOCK_PRIVATE_ENV: Record<string, Record<string, string>> = {
  local: { host: 'http://localhost:8787', password: 'local-secret' },
  staging: { password: 'staging-secret' },
};

/** Effective values per environment (private wins); `production` lacks `password` to show the missing-variable state. */
export const MOCK_ENVIRONMENTS: Record<string, Record<string, string>> = Object.fromEntries(
  Object.keys(MOCK_PUBLIC_ENV).map((name) => [name, { ...MOCK_PUBLIC_ENV[name], ...MOCK_PRIVATE_ENV[name] }]),
);

export const MOCK_DEFAULT_PRODUCTION_PATTERN = 'prod|production|live';

/** The engine's defaults, as `network_settings` returns them when nothing is stored. */
export const MOCK_DEFAULT_NETWORK: NetworkSettings = {
  connectTimeoutMs: 60_000,
  readTimeoutMs: 60_000,
  maxRedirects: 10,
  proxy: 'environment',
  proxyUrl: '',
  noProxy: '',
};

export const MOCK_ENV_FILES: EnvFile[] = [
  { path: `${MOCK_ROOT}/http-client.env.json`, relative: 'http-client.env.json', kind: 'public', gitignored: false },
  { path: `${MOCK_ROOT}/http-client.private.env.json`, relative: 'http-client.private.env.json', kind: 'private', gitignored: true },
  { path: `${MOCK_ROOT}/shelves/http-client.private.env.json`, relative: 'shelves/http-client.private.env.json', kind: 'private', gitignored: false },
];

export const MOCK_UNPROTECTED_PRIVATE_ENV_FILES = [`${MOCK_ROOT}/shelves/http-client.private.env.json`];

/** What `app_info` reports in the app; the links are the ones `src-tauri/src/commands/app.rs` opens. */
export const MOCK_APP_INFO: AppInfo = {
  version: '0.1.0',
  build: 'browser mock',
  conformanceBaseline: '2025.2',
  links: {
    repository: 'https://github.com/konradmichalik/relay',
    docs: 'https://github.com/konradmichalik/relay/tree/main/docs',
    changelog: 'https://github.com/konradmichalik/relay/releases',
    issues: 'https://github.com/konradmichalik/relay/issues',
    license: 'https://github.com/konradmichalik/relay/blob/main/LICENSE',
  },
};

/** The newest app release the mock's update check "finds", newer than `MOCK_APP_INFO.version`. */
export const MOCK_LATEST_APP_VERSION = '0.2.0';

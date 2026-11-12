// Fake request execution for the IPC mock. Event order follows the core runner
// (`crates/relay-core/src/runner/events.rs`, asserted in `tests/runner_events.rs`): `runStarted`,
// then per request `requestStarted`, `responseReceived` (only with a response), `checkResult` per
// check, `globalSet` per name, `requestFinished`; `runFinished` always ends the run.
import type { Check, PlannedRequest, ReceivedResponse, Redirect, RequestError, RequestResult, RunEvent, RunSummary } from './contract';
import type { MockRequest } from './mock-outline';
import { mockSchema } from './mock-specCheck';

export interface MockStep {
  planned: PlannedRequest;
  request: MockRequest;
}

export interface MockBody {
  contentType: string;
  /** Text, or base64 when `base64` is set. */
  data: string;
  base64: boolean;
}

export interface MockSession {
  globals: Map<string, string>;
  /** Workspace trust: `$env.*` fails the request without it, as in the app. */
  trusted: boolean;
}

export interface StepOutcome {
  result: RequestResult;
  response: ReceivedResponse | null;
  body: MockBody | null;
}

const VARIABLE = /\{\{\s*([^}]+?)\s*\}\}/g;

export function plannedId(relative: string, request: MockRequest): string {
  return `${relative}#${request.key.replace(/^#/, '')}`;
}

/** Variable names the request uses that neither the environment nor the session defines. */
export function missingVariables(request: MockRequest, env: Record<string, string>, session: MockSession): string[] {
  const names = [...request.block.matchAll(VARIABLE)].map((match) => match[1]);
  const missing = names.filter((name) => !name.startsWith('$') && !(name in env) && !session.globals.has(name));
  return [...new Set(missing)];
}

function substitute(text: string, env: Record<string, string>, session: MockSession): string {
  return text.replace(VARIABLE, (whole, name: string) => env[name] ?? session.globals.get(name) ?? whole);
}

function testNames(block: string): string[] {
  return [...block.matchAll(/client\.test\(\s*"([^"]+)"/g)].map((match) => match[1]);
}

function globalNames(block: string): string[] {
  return [...block.matchAll(/client\.global\.set\(\s*"([^"]+)"/g)].map((match) => match[1]);
}

function responseFor(method: string, url: string): { status: number; body: MockBody } {
  if (url.endsWith('.png')) {
    return { status: 200, body: { contentType: 'image/png', data: MOCK_PNG, base64: true } };
  }
  const status = url.includes('missing') ? 404 : method === 'POST' ? 201 : 200;
  const payload = url.includes('/auth/login') ? { token: 'mock-token-1' } : url.includes('/catalog/books?') ? MOCK_BOOK_PAGE : { method, url, status };
  return { status, body: { contentType: 'application/json', data: JSON.stringify(payload, null, 2), base64: false } };
}

/** Transport errors picked by a word in the URL, so the error states can be seen in the browser. */
function transportFailure(url: string): RequestError | null {
  const host = new URL(url).host;
  if (url.includes('unreachable')) return { kind: 'transport.refused', message: `connection refused: ${host}` };
  if (url.includes('timeout')) return { kind: 'transport.timeout', message: `no response from ${host} within 60 s`, phase: 'first_byte' };
  if (url.includes('tls')) return { kind: 'transport.tls', message: `TLS handshake with ${host} failed: protocol version` };
  return null;
}

function redirectsFor(url: string): Redirect[] {
  if (!url.includes('redirect')) return [];
  return [
    { status: 302, url, location: url.replace('/redirect', '/redirected') },
    { status: 301, url: url.replace('/redirect', '/redirected'), location: url.replace('/redirect', '/final') },
  ];
}

// Matches the documented `BookList` of the mock spec, plus two keys the spec does not list
// (`isbn`, `nextCursor`), so the body hover has something to mark.
const MOCK_BOOK_PAGE = {
  items: [
    { id: 1, title: 'The Quiet Shelf', author: 'Ada Brenner', year: 1998, genre: 'fiction', tags: ['library', 'night'], isbn: '978-3-16-148410-0' },
    { id: 2, title: 'Paper Rivers', author: 'Jonas Ilg', year: 2011, genre: 'poetry', tags: [], shelf: null },
  ],
  total: 42,
  nextCursor: 'b2',
};

const MOCK_PNG =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

function emptyResult(planned: PlannedRequest): RequestResult {
  return { ...planned, request: null, response: null, checks: [], globalsSet: [], warnings: [], error: null };
}

/** What sending `step` produces; `globals` set by its handler go into `session`. */
export function simulate(step: MockStep, env: Record<string, string>, session: MockSession): StepOutcome {
  const result = emptyResult(step.planned);
  if (step.request.status === 'incomplete') {
    return { result: { ...result, error: { kind: 'parse.header_missing_colon', message: `line ${step.request.line}: request has syntax errors` } }, response: null, body: null };
  }
  if (!session.trusted && step.request.block.includes('{{$env.')) {
    const message = `line ${step.request.line}: \`$env\` reads the environment; trust this folder first`;
    return { result: { ...result, error: { kind: 'resolve.env_not_allowed', message } }, response: null, body: null };
  }
  const missing = missingVariables(step.request, env, session);
  if (missing.length > 0) {
    const message = `line ${step.request.line}: variable \`${missing[0]}\` is not defined`;
    return { result: { ...result, error: { kind: 'resolve.missing_variable', message } }, response: null, body: null };
  }
  const url = substitute(step.request.url, env, session);
  const request = { method: step.request.method, url };
  const error = transportFailure(url);
  if (error) {
    return { result: { ...result, request, error }, response: null, body: null };
  }
  const { status, body } = responseFor(request.method, url);
  const sizeBytes = body.base64 ? Math.floor((body.data.length * 3) / 4) : new TextEncoder().encode(body.data).length;
  const durationMs = 40 + (url.length % 60);
  const response: ReceivedResponse = {
    status,
    durationMs,
    sizeBytes,
    timings: { dnsMs: 2, connectMs: 6, tlsMs: url.startsWith('https') ? 18 : null, firstByteMs: durationMs - 12, downloadMs: 1, totalMs: durationMs },
    headers: [
      ['content-type', body.contentType],
      ['content-length', String(sizeBytes)],
    ],
    redirects: redirectsFor(url),
  };
  const checks: Check[] = testNames(step.request.block).map((name) =>
    status < 400
      ? { name, status: 'passed', message: null, line: null }
      : { name, status: 'failed', message: `expected 200, got ${status}`, line: null },
  );
  const globalsSet = globalNames(step.request.block);
  for (const name of globalsSet) session.globals.set(name, 'mock-token-1');
  return {
    result: { ...result, request, response: { status, durationMs, sizeBytes }, checks, globalsSet, schema: mockSchema(request.method, url, status) },
    response,
    body,
  };
}

/** The events of one finished step, in core order after `requestStarted`. */
export function stepEvents(outcome: StepOutcome): RunEvent[] {
  const { result, response } = outcome;
  const events: RunEvent[] = [];
  if (response) events.push({ type: 'responseReceived', id: result.id, response });
  for (const check of result.checks) events.push({ type: 'checkResult', id: result.id, check });
  for (const name of result.globalsSet) events.push({ type: 'globalSet', id: result.id, name });
  events.push({ type: 'requestFinished', result });
  return events;
}

function outcomeOf(result: RequestResult): 'passed' | 'failed' | 'transport' | 'parse' {
  const kind = result.error?.kind ?? '';
  if (kind.startsWith('parse.') || kind.startsWith('resolve.')) return 'parse';
  if (kind.startsWith('transport.')) return 'transport';
  if (result.error || result.checks.some((check) => check.status === 'failed')) return 'failed';
  return 'passed';
}

/** Same shape as the JSON report (`docs/output-schema.md`). */
export function summary(results: RequestResult[], environment: string | null, workspace: string, startedAt: number, cancelled = false): RunSummary {
  const outcomes = results.map(outcomeOf);
  const failedCode = outcomes.includes('parse') ? 3 : outcomes.includes('transport') ? 2 : outcomes.includes('failed') ? 1 : 0;
  const exitCode = cancelled ? 130 : failedCode;
  const count = (wanted: string[]) => outcomes.filter((outcome) => wanted.includes(outcome)).length;
  return {
    schemaVersion: 1,
    tool: { name: 'relay', version: '0.1.0-mock' },
    run: {
      startedAt: new Date(startedAt).toISOString(),
      durationMs: Date.now() - startedAt,
      environment,
      workspace,
      status: exitCode === 0 ? 'passed' : 'failed',
      exitCode,
      counts: { requests: results.length, passed: count(['passed']), failed: count(['failed']), skipped: 0, errors: count(['transport', 'parse']) },
    },
    results,
  };
}

// The spec commands of the in-memory mock (docs/ipc.md, "Mock"): the synthetic specs of
// `mock-spec-data.ts`, matching with the mock environments, choices and remote specs in memory.
// Nothing touches the network; "fetching" a URL with `unreachable` in it fails.
import { MOCK_ENVIRONMENTS } from './mock-data';
import { mockRequests } from './mock-outline';
import { mockRemoteSpec, mockSpecs, type MockSpec } from './mock-spec-data';
import type {
  AskServerQuery,
  AskServerResult,
  OperationChoice,
  OperationDocs,
  OperationRef,
  RequestSpecMatch,
  SpecCoverage,
  SpecEndpoint,
  SpecEvent,
  SpecMatchQuery,
  SpecOverview,
  SpecSummary,
} from './spec-contract';
import { bestEndpoints, pathOfUrl, templateScore } from '../spec/templates';

const PROBE_PATHS = ['/openapi.json', '/v3/api-docs', '/swagger.json', '/api-docs'];

function endpointOf(op: OperationDocs): SpecEndpoint {
  const { specId, method, path, summary, operationId, deprecated } = op;
  return { specId, method, path, summary, operationId, deprecated };
}

const refOf = (ref: OperationRef) => `${ref.specId} ${ref.method} ${ref.path}`;

const sameRef = (a: OperationRef, b: OperationRef) => a.specId === b.specId && a.method === b.method && a.path === b.path;

export class MockSpecs {
  private readonly files: MockSpec[];
  private readonly remote: MockSpec[] = [];
  private readonly choices = new Map<string, OperationRef>();
  private readonly listeners = new Set<(event: SpecEvent) => void>();
  private readonly relative: (path: string) => string;

  constructor(root: string, relative: (path: string) => string) {
    this.files = mockSpecs(root);
    this.relative = relative;
  }

  private all(): MockSpec[] {
    return [...this.files, ...this.remote];
  }

  private ready(): MockSpec[] {
    return this.all().filter((spec) => spec.summary.state === 'ready');
  }

  overview(): SpecOverview {
    return {
      specs: this.all().map((spec) => spec.summary),
      endpoints: this.ready().flatMap((spec) => spec.operations.map(endpointOf)),
      indexing: false,
    };
  }

  match(query: SpecMatchQuery): RequestSpecMatch[] {
    const ready = this.ready();
    if (ready.length === 0) return [];
    const env = query.environment === null ? {} : (MOCK_ENVIRONMENTS[query.environment] ?? {});
    const endpoints = ready.flatMap((spec) => spec.operations.map(endpointOf));
    const file = this.relative(query.path);
    return mockRequests(query.text).requests.map((request): RequestSpecMatch => {
      const url = request.url.replace(/\{\{\s*([^}\s]+)\s*\}\}/g, (whole, name: string) => env[name] ?? whole);
      const path = pathOfUrl(url);
      const candidates = bestEndpoints(endpoints, request.method, path);
      const base = { index: request.index, key: request.key };
      if (candidates.length === 1) return { ...base, kind: 'matched', operation: candidates[0], chosen: false, candidates: [] };
      if (candidates.length > 1) {
        const choice = this.choices.get(`${file}#${request.key}`);
        const chosen = choice && candidates.find((candidate) => sameRef(candidate, choice));
        return chosen ? { ...base, kind: 'matched', operation: chosen, chosen: true, candidates } : { ...base, kind: 'ambiguous', candidates };
      }
      const methods = [...new Set(endpoints.filter((endpoint) => templateScore(endpoint.path, path)).map((endpoint) => endpoint.method))];
      return { ...base, kind: 'notInSpec', methods };
    });
  }

  /** Coverage the way the core counts it: an ambiguous request reaches every candidate. */
  coverage(files: { path: string; text: string }[], environment: string | null): SpecCoverage {
    const reached = new Set<string>();
    for (const file of files) {
      for (const match of this.match({ path: file.path, text: file.text, environment })) {
        const hit = match.kind === 'matched' ? [match.operation, ...match.candidates] : match.kind === 'ambiguous' ? match.candidates : [];
        hit.forEach((endpoint) => reached.add(refOf(endpoint)));
      }
    }
    const endpoints = this.overview().endpoints;
    const uncovered = endpoints.filter((endpoint) => !reached.has(refOf(endpoint)));
    return { covered: endpoints.length - uncovered.length, total: endpoints.length, uncovered };
  }

  choose(choice: OperationChoice): void {
    const key = `${this.relative(choice.path)}#${choice.key}`;
    if (choice.operation) this.choices.set(key, choice.operation);
    else this.choices.delete(key);
  }

  docs(ref: OperationRef): OperationDocs | null {
    const spec = this.ready().find((candidate) => candidate.summary.id === ref.specId);
    return spec?.operations.find((op) => sameRef(op, ref)) ?? null;
  }

  add(url: string): SpecSummary {
    if (!/^https?:\/\/[^/]+/i.test(url)) {
      throw { kind: 'spec.invalid_url', message: `${url} is not an http or https URL` };
    }
    if (url.includes('unreachable')) {
      throw { kind: 'spec.fetch_failed', message: `cannot reach ${new URL(url).host}: connection refused` };
    }
    const spec = mockRemoteSpec(url, Date.now());
    const at = this.remote.findIndex((existing) => existing.summary.id === url);
    if (at >= 0) this.remote[at] = spec;
    else this.remote.push(spec);
    this.emit();
    return spec.summary;
  }

  reload(url: string): SpecSummary {
    if (!this.remote.some((spec) => spec.summary.id === url)) {
      throw { kind: 'spec.unknown_spec', message: `${url} is not a remote spec of this workspace` };
    }
    return this.add(url);
  }

  remove(url: string): void {
    const at = this.remote.findIndex((spec) => spec.summary.id === url);
    if (at >= 0) {
      this.remote.splice(at, 1);
      this.emit();
    }
  }

  ask(query: AskServerQuery): AskServerResult {
    const env = query.environment === null ? {} : (MOCK_ENVIRONMENTS[query.environment] ?? {});
    const first = mockRequests(query.text ?? '')
      .requests.map((request) => request.url.replace(/\{\{\s*([^}\s]+)\s*\}\}/g, (whole, name: string) => env[name] ?? whole))
      .find((url) => /^https?:\/\//i.test(url));
    if (!first) {
      throw { kind: 'spec.no_host', message: 'no request of this file resolves to an http or https URL in this environment' };
    }
    const origin = new URL(first).origin;
    // The mock "server" answers on the second path, so the probing order is visible.
    const tried = PROBE_PATHS.slice(0, 2).map((path) => origin + path);
    const found = tried[1];
    return { origin, tried, found, spec: this.add(found) };
  }

  listen(listener: (event: SpecEvent) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private emit(): void {
    for (const listener of this.listeners) listener({ type: 'specsChanged' });
  }
}

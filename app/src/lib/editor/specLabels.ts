// Block header labels from spec matches: "POST /auth/login · Log in", a chooser for ambiguous
// matches, "not in spec" otherwise (concept §7.3).
import type { RequestSpecMatch, SpecEndpoint } from '../ipc/spec-contract';
import type { SpecLabel } from './requestBlocks';

export function endpointLabel(endpoint: SpecEndpoint): string {
  return endpoint.summary ? `${endpoint.method} ${endpoint.path} · ${endpoint.summary}` : `${endpoint.method} ${endpoint.path}`;
}

/** Option values of the chooser; `endpointRef` reads them back. */
export function endpointValue(endpoint: SpecEndpoint): string {
  return JSON.stringify([endpoint.specId, endpoint.method, endpoint.path]);
}

export function endpointRef(value: string): { specId: string; method: string; path: string } | null {
  try {
    const parsed: unknown = JSON.parse(value);
    if (Array.isArray(parsed) && parsed.length === 3 && parsed.every((part) => typeof part === 'string')) {
      const [specId, method, path] = parsed as string[];
      return { specId, method, path };
    }
  } catch {
    // Not one of our option values.
  }
  return null;
}

export function specLabels(matches: readonly RequestSpecMatch[]): Map<number, SpecLabel> {
  const labels = new Map<number, SpecLabel>();
  for (const match of matches) {
    if (match.kind === 'matched') {
      labels.set(match.index, { kind: 'matched', text: endpointLabel(match.operation), deprecated: match.operation.deprecated });
    } else if (match.kind === 'ambiguous') {
      const options = match.candidates.map((candidate) => ({ value: endpointValue(candidate), text: `${endpointLabel(candidate)} (${candidate.specId})` }));
      labels.set(match.index, { kind: 'ambiguous', options });
    } else {
      labels.set(match.index, { kind: 'notInSpec' });
    }
  }
  return labels;
}

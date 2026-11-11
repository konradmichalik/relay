// Last-run glyph per file (concept §6.2): ✓ all passed, ✕ at least one failed, – not run. The
// latest result of every request counts, so a single Send updates its file's badge as well.
import type { HttpFile, RequestResult } from '../ipc/contract';

export type LastRun = HttpFile['lastRun'];

/** Per file (relative path), per request id: did its latest run pass? */
export type RunResults = ReadonlyMap<string, ReadonlyMap<string, boolean>>;

export function resultPassed(result: RequestResult): boolean {
  return result.error === null && result.checks.every((check) => check.status !== 'failed');
}

export function recordResult(results: RunResults, result: RequestResult): Map<string, Map<string, boolean>> {
  const next = new Map([...results].map(([file, requests]) => [file, new Map(requests)]));
  const requests = next.get(result.file) ?? new Map<string, boolean>();
  requests.set(result.id, resultPassed(result));
  next.set(result.file, requests);
  return next;
}

/** A run of whole files starts over for those files; earlier single sends no longer count. */
export function clearFiles(results: RunResults, files: readonly string[]): Map<string, Map<string, boolean>> {
  return new Map([...results].filter(([file]) => !files.includes(file)).map(([file, r]) => [file, new Map(r)]));
}

export function fileGlyph(results: RunResults, relative: string, fallback: LastRun): LastRun {
  const requests = results.get(relative);
  if (!requests || requests.size === 0) {
    return fallback;
  }
  return [...requests.values()].every(Boolean) ? 'passed' : 'failed';
}

export const GLYPHS: Record<LastRun, string> = { passed: '✓', failed: '✕', notRun: '–' };

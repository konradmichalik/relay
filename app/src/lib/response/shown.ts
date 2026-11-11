// One shape for what the panel shows, whether it is the live response or a history entry.
import type { Check, History, Timings } from '../ipc/contract';
import type { ResponseState } from '../views';

export interface Action {
  label: string;
  run: () => void;
  primary?: boolean;
}

export interface Shown {
  method: string;
  url: string;
  /** `null` when nothing came back. */
  status: number | null;
  durationMs: number | null;
  sizeBytes: number | null;
  headers: [string, string][];
  /** Only live responses carry phase timings; history keeps the total. */
  timings: Timings | null;
  checks: Check[];
  globalsSet: string[];
  error: { kind: string; message: string } | null;
  bodyUrl: string | null;
  bodyTruncated: boolean;
  /** Set when browsing history. */
  past: { timestampMs: number; environment: string | null } | null;
}

export function shownResponse(
  state: ResponseState,
  history: History | null,
  position: number | null,
  historyBodyUrl: (entryId: string) => string,
): Shown | null {
  const entry = position === null ? undefined : history?.entries[position - 1];
  if (entry) {
    return {
      method: entry.method,
      url: entry.url,
      status: entry.status,
      durationMs: entry.durationMs,
      sizeBytes: entry.sizeBytes,
      headers: entry.headers,
      timings: null,
      checks: entry.checks,
      globalsSet: [],
      error: entry.error,
      bodyUrl: entry.status === null ? null : historyBodyUrl(entry.id),
      bodyTruncated: entry.bodyTruncated,
      past: { timestampMs: entry.timestampMs, environment: entry.environment },
    };
  }
  if (state.kind !== 'done') {
    return null;
  }
  const { response, result } = state;
  return {
    method: state.method,
    url: state.url,
    status: response?.status ?? null,
    durationMs: response?.durationMs ?? null,
    sizeBytes: response?.sizeBytes ?? null,
    headers: response?.headers ?? [],
    timings: response?.timings ?? null,
    checks: result.checks,
    globalsSet: result.globalsSet,
    error: result.error,
    bodyUrl: state.bodyUrl,
    bodyTruncated: false,
    past: null,
  };
}

/**
 * History positions are 1-based, oldest first; the live response is the newest entry `m / m`.
 * `undefined` means the move is not possible, `null` means "back to the live response".
 */
export function previousPosition(position: number | null, total: number, hasLive: boolean): number | undefined {
  const current = position ?? (hasLive ? total : total + 1);
  return current - 1 >= 1 ? current - 1 : undefined;
}

export function nextPosition(position: number | null, total: number, hasLive: boolean): number | null | undefined {
  if (position === null) {
    return undefined;
  }
  const target = position + 1;
  if (target > total || (target === total && hasLive)) {
    return null;
  }
  return target;
}

/** The `n` of `n / m`; `null` hides the counter. */
export function displayedPosition(position: number | null, total: number, hasLive: boolean): number | null {
  if (total === 0) {
    return null;
  }
  return position ?? (hasLive ? total : null);
}

/** `[` and `]` must not fire while the user types in a field or in the editor. */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) {
    return false;
  }
  return target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])') !== null;
}

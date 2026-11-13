// One shape for what the panel shows, whether it is the live response or a history entry.
import { t } from '../i18n';
import type { BodySource, Check, History, Redirect, RequestError, SchemaResult, Timings } from '../ipc/contract';
import type { ResponseState } from '../views';
import { errorLook, statusLine } from './status';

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
  error: RequestError | null;
  bodyUrl: string | null;
  /** Where the body is kept, for saving it; `null` without a body. */
  bodySource: BodySource | null;
  /** Redirects followed before this response, in order. */
  redirects: Redirect[];
  bodyTruncated: boolean;
  /** Set when browsing history. */
  past: { timestampMs: number; environment: string | null } | null;
  /** The spec check of a live response; history does not keep it. */
  schema: SchemaResult | null;
  /** When the response came, milliseconds since the epoch; `null` when unknown. */
  at: number | null;
}

export function shownResponse(
  state: ResponseState,
  history: History | null,
  position: number | null,
  historyBodyUrl: (entryId: string) => string,
): Shown | null {
  const entry = position === null ? undefined : history?.entries[position - 1];
  if (entry && history) {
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
      bodySource: entry.status === null ? null : { historyKey: history.key, entryId: entry.id },
      redirects: entry.redirects,
      bodyTruncated: entry.bodyTruncated,
      past: { timestampMs: entry.timestampMs, environment: entry.environment },
      schema: null,
      at: entry.timestampMs,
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
    bodySource: state.bodySource,
    redirects: response?.redirects ?? [],
    bodyTruncated: false,
    past: null,
    schema: result.schema ?? null,
    at: state.finishedAt ?? null,
  };
}

/** The status row's text: `200 OK`, the error title, or "Cancelled". */
export function shownLabel(shown: Shown): string {
  if (shown.status !== null) {
    return statusLine(shown.status);
  }
  return shown.error ? t(errorLook(shown.error, shown.url).title) : t('response.cancelled');
}

/** The spec check line's text, also spoken with the response when the response departs from the spec. */
export function schemaSummary(schema: SchemaResult, status: number | null): string {
  switch (schema.status) {
    case 'deviates': {
      const count = schema.deviations.length + schema.moreDeviations;
      return count === 1 ? t('response.schema.deviationsOne') : t('response.schema.deviations', { count: String(count) });
    }
    case 'undocumentedStatus':
      return t('response.schema.undocumented', { status: String(status ?? '') });
    case 'skipped':
      return t('response.schema.skipped');
    default:
      return schema.schemaName
        ? t('response.schema.matches', { response: schema.response ?? '', schema: schema.schemaName })
        : t('response.schema.matchesPlain', { response: schema.response ?? '' });
  }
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

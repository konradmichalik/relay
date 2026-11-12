// Pure logic of the "Diff" response tab (concept §6.3): which response is compared, the summary
// line and how values are written. The comparison itself comes from `relay_core::diff`.
import { t } from '../i18n';
import type { HeaderChange, History, ResponseDiff } from '../ipc/contract';
import { formatSize } from './format';
import { isTypingTarget } from './shown';

const VALUE_LIMIT = 200;

/** What the Diff tab compares: entry `current` (1-based) of `history` with an earlier entry. */
export interface DiffSource {
  history: History;
  current: number;
  load: (currentId: string, baseId: string) => Promise<ResponseDiff>;
}

/** The Diff tab of the response tabs; `open` survives stepping through history with `[` and `]`. */
export interface DiffTab {
  source: DiffSource;
  open: boolean;
  onOpen: (open: boolean) => void;
}

/**
 * History position of the response the tab compares: the browsed one, or the newest entry for the
 * live response (which history stores as `m / m`). `null` when there is no earlier response.
 */
export function diffCurrent(position: number | null, total: number, hasLive: boolean): number | null {
  const current = position ?? (hasLive ? total : null);
  return current !== null && current >= 2 && current <= total ? current : null;
}

export function shownHeaders(headers: HeaderChange[], showVolatile: boolean): HeaderChange[] {
  return showVolatile ? headers : headers.filter((header) => !header.volatile);
}

const statusText = (status: number | null): string => (status === null ? t('response.diff.noResponse') : String(status));

/** `Status 200 → 404 · 3 headers · 5 fields changed`; "No differences" when nothing shown differs. */
export function diffSummary(diff: ResponseDiff, showVolatile: boolean): string {
  const { before, after } = diff.status;
  const headers = shownHeaders(diff.headers, showVolatile).length;
  const parts: string[] = [];
  if (headers > 0) {
    parts.push(t(headers === 1 ? 'response.diff.headersOne' : 'response.diff.headers', { count: String(headers) }));
  }
  const body = diff.body;
  if (body.kind === 'json') {
    const fields = body.changes.length + body.omitted;
    parts.push(t(fields === 1 ? 'response.diff.fieldsOne' : 'response.diff.fields', { count: String(fields) }));
  } else if (body.kind === 'text') {
    parts.push(t('response.diff.lines', { added: String(body.added), removed: String(body.removed) }));
  } else if (body.kind === 'opaque') {
    parts.push(t(body.beforeSize === body.afterSize ? 'response.diff.sizesEqual' : 'response.diff.sizesDiffer'));
  }
  if (before === after && parts.length === 0) {
    return t('response.diff.none');
  }
  const status =
    before === after
      ? t('response.diff.statusSame', { status: statusText(after) })
      : t('response.diff.status', { before: statusText(before), after: statusText(after) });
  return [status, ...parts].join(' · ');
}

/** Compact JSON, cut after 200 characters. */
export function formatValue(value: unknown): string {
  const text = JSON.stringify(value) ?? String(value);
  return text.length > VALUE_LIMIT ? `${text.slice(0, VALUE_LIMIT)}…` : text;
}

export function formatSizes(before: number, after: number): string {
  return before === after
    ? t('response.diff.sizeSame', { size: formatSize(after) })
    : t('response.diff.sizeChange', { before: formatSize(before), after: formatSize(after) });
}

/**
 * `{` older base, `}` newer base. Braces, so `[` and `]` stay the history stepper; ⌥ is allowed
 * because some layouts (German) type braces with it.
 */
export function isDiffKey(event: KeyboardEvent): 'older' | 'newer' | null {
  if (event.metaKey || event.ctrlKey || event.defaultPrevented || isTypingTarget(event.target)) {
    return null;
  }
  return event.key === '{' ? 'older' : event.key === '}' ? 'newer' : null;
}

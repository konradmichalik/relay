// Pure logic of the form view (concept §5.2, §6.8): which sections show, the request the form
// edits and when ⌘Z belongs to the editor history instead of the focused field.
import type { RequestForm } from '../ipc/form-contract';
import type { RequestOutline } from '../ipc/contract';

export type Section = 'query' | 'headers' | 'body';

export const SECTIONS: readonly Section[] = ['query', 'headers', 'body'];

export const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'] as const;

/** Sections appear only when the request uses them or the user just added one (Bruno lesson). */
export function visibleSections(form: RequestForm, added: ReadonlySet<Section>): Section[] {
  const used: Record<Section, boolean> = {
    query: form.query.length > 0,
    headers: form.headers.length > 0,
    body: form.body.kind !== 'none',
  };
  return SECTIONS.filter((section) => used[section] || added.has(section));
}

/** The request the form shows: the one under the editor cursor, else the first. */
export function formRequest(requests: readonly RequestOutline[], active: number | null): number | null {
  if (active !== null && requests.some((request) => request.index === active)) return active;
  return requests[0]?.index ?? null;
}

/** The methods the picker offers; a custom method of the file stays selectable. */
export function methodChoices(current: string): string[] {
  return (METHODS as readonly string[]).includes(current) ? [...METHODS] : [...METHODS, current];
}

/** A value input left empty keeps a parameter without `=` as it was. */
export function paramValue(input: string, before: string | null): string | null {
  return input === '' && before === null ? null : input;
}

/** Whether ⌘Z goes to the editor history: no field holds an edit that is not written yet. */
export function undoGoesToHistory(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement)) return true;
  const committed = target.dataset.committed;
  return committed !== undefined && target.value === committed;
}

export function isUndoKey(event: KeyboardEvent): 'undo' | 'redo' | null {
  if (!(event.metaKey || event.ctrlKey) || event.altKey || event.code !== 'KeyZ') return null;
  return event.shiftKey ? 'redo' : 'undo';
}

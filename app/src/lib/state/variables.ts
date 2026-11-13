// Pure logic of the variables screen: which rows show, in which order, and where a definition is.
import type { VariableEntry, VariableSource, VariableSourceKind } from '../ipc/contract';

/** `all`, only the missing names, or the names one kind of source decides. */
export type VariableFilter = 'all' | 'missing' | VariableSourceKind;

/** Used by the active file and defined nowhere: a send would be refused. */
export const isMissing = (entry: VariableEntry): boolean => entry.used && entry.source === null && !entry.blockedByTrust;

/** Missing names first, then the rest, each by name; filtered by `filter` and the search `query`. */
export function visibleEntries(entries: readonly VariableEntry[], query: string, filter: VariableFilter): VariableEntry[] {
  const needle = query.trim().toLowerCase();
  const matches = (entry: VariableEntry): boolean =>
    needle === '' ||
    [entry.name, entry.masked ? null : entry.value, entry.source?.file, ...entry.overrides.map((source) => source.file)].some((field) =>
      field?.toLowerCase().includes(needle),
    );
  const passes = (entry: VariableEntry): boolean =>
    filter === 'all' || (filter === 'missing' ? isMissing(entry) : entry.source?.kind === filter);
  const byName = (a: VariableEntry, b: VariableEntry) => a.name.localeCompare(b.name);
  const shown = entries.filter((entry) => passes(entry) && matches(entry));
  return [...shown.filter(isMissing).sort(byName), ...shown.filter((entry) => !isMissing(entry)).sort(byName)];
}

/** The source kinds that decide at least one name, in precedence order, for the filter. */
export function decidingKinds(entries: readonly VariableEntry[]): VariableSourceKind[] {
  const order: VariableSourceKind[] = ['preRequest', 'inline', 'global', 'privateEnv', 'publicEnv', 'processEnv', 'dynamic'];
  return order.filter((kind) => entries.some((entry) => entry.source?.kind === kind));
}

/**
 * Where a definition lives: an in-place variable opens its `.http` file at the line; env files
 * are not opened in the editor, so they show as `path:line` to copy.
 */
export type Definition = { kind: 'open'; file: string; line: number } | { kind: 'location'; text: string } | null;

export function definitionOf(source: VariableSource | null): Definition {
  if (source === null || source.file === null) return null;
  if (source.kind === 'inline' && source.line !== null) return { kind: 'open', file: source.file, line: source.line };
  return { kind: 'location', text: source.line === null ? source.file : `${source.file}:${source.line}` };
}

/** `name` may be saved into the private env file: it is missing and an environment is selected. */
export const canSave = (entry: VariableEntry, environment: string | null): boolean => environment !== null && isMissing(entry);

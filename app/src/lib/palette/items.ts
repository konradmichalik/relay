// The entries of the command palette (⌘K) and their ranking: requests of the workspace, menu
// commands and the variables of the active environment, in that group order.
import type { CommandId } from '../commands';
import type { FileOutline, HttpFile, RequestSpecMatch, SpecEndpoint, VariableInfo } from '../ipc/contract';
import { parseQuery, scoreFields, type PaletteGroup } from './match';

interface ItemBase {
  /** Unique over all items; also the DOM id suffix of the option. */
  id: string;
  label: string;
  /** Searched besides `label`. */
  fields: string[];
}

export interface RequestItem extends ItemBase {
  kind: 'request';
  path: string;
  index: number;
  method: string;
  /** Relative file path. */
  detail: string;
}

export interface CommandItem extends ItemBase {
  kind: 'command';
  command: CommandId;
  shortcut: string | null;
}

export interface VariableItem extends ItemBase {
  kind: 'variable';
  /** `***` for private values, `null` when only known at send time. */
  value: string | null;
  masked: boolean;
  /** Where the value comes from, already described for display. */
  detail: string;
}

/** An operation of a spec (concept §7.4); `requests` are the requests that match it. */
export interface EndpointItem extends ItemBase {
  kind: 'endpoint';
  endpoint: SpecEndpoint;
  requests: { path: string; index: number }[];
}

export type PaletteItem = RequestItem | EndpointItem | CommandItem | VariableItem;

export interface RankedGroup {
  group: PaletteGroup;
  items: PaletteItem[];
}

const GROUP_ORDER: PaletteGroup[] = ['request', 'endpoint', 'command', 'variable'];
// Enough to scroll through; a longer list means the query should be narrower.
const MAX_PER_GROUP = 50;

export function requestItems(files: readonly HttpFile[], outlineFor: (path: string) => FileOutline | null): RequestItem[] {
  return files.flatMap((file) =>
    (outlineFor(file.path)?.requests ?? []).map((request) => {
      return {
        kind: 'request' as const,
        id: `request-${file.relative}-${request.index}`,
        // The method shows in its own column, as in the sidebar.
        label: request.name ?? request.url,
        fields: [`${request.method} ${request.url}`, file.relative],
        path: file.path,
        index: request.index,
        method: request.method,
        detail: file.relative,
      };
    }),
  );
}

const sameEndpoint = (a: SpecEndpoint, b: SpecEndpoint) => a.specId === b.specId && a.method === b.method && a.path === b.path;

/** Endpoints of every ready spec, each with the requests matched to it so far. */
export function endpointItems(endpoints: readonly SpecEndpoint[], matches: Readonly<Record<string, readonly RequestSpecMatch[]>>): EndpointItem[] {
  return endpoints.map((endpoint) => {
    const requests = Object.entries(matches).flatMap(([path, list]) =>
      list.filter((match) => match.kind === 'matched' && sameEndpoint(match.operation, endpoint)).map((match) => ({ path, index: match.index })),
    );
    return {
      kind: 'endpoint',
      id: `endpoint-${endpoint.specId}-${endpoint.method}-${endpoint.path}`,
      label: endpoint.path,
      fields: [`${endpoint.method} ${endpoint.path}`, endpoint.summary ?? '', endpoint.operationId ?? ''],
      endpoint,
      requests,
    };
  });
}

export function commandItems(
  ids: readonly CommandId[],
  label: (id: CommandId) => string,
  shortcut: (id: CommandId) => string | null,
): CommandItem[] {
  return ids.map((command) => ({
    kind: 'command',
    id: `command-${command}`,
    label: label(command),
    // The id keeps English words findable in a translated UI.
    fields: [label(command), command],
    command,
    shortcut: shortcut(command),
  }));
}

export function variableItems(infos: readonly VariableInfo[], describe: (info: VariableInfo) => string): VariableItem[] {
  return infos.map((info) => ({
    kind: 'variable',
    id: `variable-${info.name}`,
    label: info.name,
    fields: [info.name],
    value: info.value,
    masked: info.masked,
    detail: describe(info),
  }));
}

/** Groups in fixed order, each sorted by score (stable), without empty groups. */
export function rankItems(items: readonly PaletteItem[], raw: string): RankedGroup[] {
  const query = parseQuery(raw);
  return GROUP_ORDER.filter((group) => query.group === null || query.group === group)
    .map((group) => {
      const scored = items
        .filter((item) => item.kind === group)
        .map((item) => ({ item, score: scoreFields(query.text, [item.label, ...item.fields]) }))
        .filter((entry): entry is { item: PaletteItem; score: number } => entry.score !== null)
        .sort((a, b) => b.score - a.score);
      return { group, items: scored.slice(0, MAX_PER_GROUP).map((entry) => entry.item) };
    })
    .filter((group) => group.items.length > 0);
}

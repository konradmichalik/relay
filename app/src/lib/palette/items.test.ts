import { describe, expect, it } from 'vitest';
import type { FileOutline, HttpFile, RequestOutline, VariableInfo } from '../ipc/contract';
import { commandItems, rankItems, requestItems, variableItems, type PaletteItem } from './items';

const file = (relative: string): HttpFile => ({
  path: `/w/${relative}`,
  relative,
  readOnly: false,
  outsideRoot: false,
  requestCount: 1,
  lastRun: 'notRun',
});

const request = (index: number, name: string | null, method: string, url: string): RequestOutline => ({
  index,
  key: name ?? `#${index + 1}`,
  name,
  method,
  url,
  line: 1,
  span: { start: 0, end: 1 },
  status: 'complete',
});

const outline = (path: string, requests: RequestOutline[]): FileOutline => ({
  path,
  requestCount: requests.length,
  diagnosticCount: 0,
  requests,
  diagnostics: [],
  dialect: 'jetBrains',
});

describe('palette items', () => {
  it('lists the requests of every file with an outline, unnamed ones by their URL as in the sidebar', () => {
    const files = [file('catalog.http'), file('shelves/shelves.http'), file('later.http')];
    const outlines: Record<string, FileOutline> = {
      '/w/catalog.http': outline('/w/catalog.http', [request(0, 'List books', 'GET', '{{host}}/books')]),
      '/w/shelves/shelves.http': outline('/w/shelves/shelves.http', [request(0, null, 'POST', '{{host}}/shelves')]),
    };
    const items = requestItems(files, (path) => outlines[path] ?? null);
    expect(items.map((item) => [item.label, item.detail])).toEqual([
      ['List books', 'catalog.http'],
      ['{{host}}/shelves', 'shelves/shelves.http'],
    ]);
    expect(items[1]).toMatchObject({ kind: 'request', path: '/w/shelves/shelves.http', index: 0, method: 'POST' });
  });

  it('lists commands with their label and shortcut', () => {
    const items = commandItems(['run.send', 'app.settings'], (id) => `label ${id}`, (id) => (id === 'run.send' ? '⌘↵' : null));
    expect(items.map((item) => [item.command, item.label, item.shortcut])).toEqual([
      ['run.send', 'label run.send', '⌘↵'],
      ['app.settings', 'label app.settings', null],
    ]);
  });

  it('lists variables with the masked value as given', () => {
    const info: VariableInfo = {
      name: 'password',
      value: '***',
      masked: true,
      source: { kind: 'privateEnv', file: 'http-client.private.env.json', environment: 'local', line: null },
      overrides: [],
      blockedByTrust: false,
    };
    const [item] = variableItems([info], () => 'Private env file');
    expect(item).toMatchObject({ kind: 'variable', label: 'password', value: '***', masked: true, detail: 'Private env file' });
  });
});

describe('rankItems', () => {
  const items: PaletteItem[] = [
    ...requestItems([file('catalog.http')], () =>
      outline('/w/catalog.http', [request(0, 'List books', 'GET', '/books'), request(1, 'Cover image', 'GET', '/cover')]),
    ),
    ...commandItems(['view.toggleSidebar', 'run.send'], (id) => (id === 'run.send' ? 'Send Request' : 'Toggle Sidebar'), () => null),
  ];

  it('keeps the order and groups for an empty query', () => {
    const groups = rankItems(items, '');
    expect(groups.map((group) => [group.group, group.items.map((item) => item.label)])).toEqual([
      ['request', ['List books', 'Cover image']],
      ['command', ['Toggle Sidebar', 'Send Request']],
    ]);
  });

  it('drops what does not match and sorts each group by score', () => {
    const groups = rankItems(items, 'co');
    expect(groups.map((group) => group.items.map((item) => item.label))).toEqual([['Cover image', 'List books']]);
  });

  it('finds requests by file name and method', () => {
    expect(rankItems(items, 'catalog get').flatMap((group) => group.items.map((item) => item.label))).toEqual([
      'List books',
      'Cover image',
    ]);
  });

  it('limits the search to one group with a prefix', () => {
    const groups = rankItems(items, '>s');
    expect(groups.map((group) => group.group)).toEqual(['command']);
    expect(groups[0].items.map((item) => item.label)).toEqual(['Send Request', 'Toggle Sidebar']);
  });
});

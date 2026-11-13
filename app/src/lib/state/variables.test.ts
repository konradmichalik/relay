import { describe, expect, it } from 'vitest';
import type { VariableEntry, VariableSource } from '../ipc/contract';
import { canSave, decidingKinds, definitionOf, isMissing, visibleEntries } from './variables';

const source = (kind: VariableSource['kind'], file: string | null = null, line: number | null = null): VariableSource => ({
  kind,
  file,
  environment: kind.endsWith('Env') ? 'local' : null,
  line,
});

const entry = (name: string, overrides: Partial<VariableEntry> = {}): VariableEntry => ({
  name,
  value: 'v',
  masked: false,
  source: source('publicEnv', 'http-client.env.json', 2),
  overrides: [],
  blockedByTrust: false,
  used: false,
  ...overrides,
});

const entries = [
  entry('host', { value: 'h.example', used: true }),
  entry('zeta', { value: null, source: null, used: true }),
  entry('token', { value: '***', masked: true, source: source('privateEnv', 'http-client.private.env.json', 3) }),
  entry('alpha', { value: null, source: null, used: true }),
  entry('page', { value: '2', source: source('inline', 'api.http', 1) }),
  entry('unused', { value: null, source: null, used: false }),
];

describe('visibleEntries', () => {
  it('puts missing names first, each group by name', () => {
    expect(visibleEntries(entries, '', 'all').map((e) => e.name)).toEqual(['alpha', 'zeta', 'host', 'page', 'token', 'unused']);
  });

  it('filters by missing, by source kind and by search, never matching a masked value', () => {
    expect(visibleEntries(entries, '', 'missing').map((e) => e.name)).toEqual(['alpha', 'zeta']);
    expect(visibleEntries(entries, '', 'inline').map((e) => e.name)).toEqual(['page']);
    expect(visibleEntries(entries, 'EXAMPLE', 'all').map((e) => e.name)).toEqual(['host']);
    expect(visibleEntries(entries, 'private.env', 'all').map((e) => e.name)).toEqual(['token']);
    expect(visibleEntries(entries, '***', 'all')).toEqual([]);
  });
});

describe('visibleEntries with a file name as the search', () => {
  it('also finds the names a file defines but another file overrides, so a click on it never shows an empty list', () => {
    const overridden = entry('host', {
      source: source('privateEnv', 'http-client.private.env.json', 3),
      overrides: [source('publicEnv', 'http-client.env.json', 2)],
    });
    const mine = entry('token', { source: source('publicEnv', 'http-client.env.json', 4) });
    const other = entry('page', { source: source('privateEnv', 'http-client.private.env.json', 5) });

    const found = visibleEntries([overridden, mine, other], 'http-client.env.json', 'all');

    expect(found.map((e) => e.name)).toEqual(['host', 'token']);
  });
});

describe('isMissing and canSave', () => {
  it('needs a use without any source; saving also needs an environment', () => {
    expect(entries.filter(isMissing).map((e) => e.name)).toEqual(['zeta', 'alpha']);
    expect(isMissing(entry('env', { source: null, used: true, blockedByTrust: true }))).toBe(false);
    expect(canSave(entries[1], 'local')).toBe(true);
    expect(canSave(entries[1], null)).toBe(false);
    expect(canSave(entries[0], 'local')).toBe(false);
  });
});

describe('decidingKinds', () => {
  it('lists the kinds that decide a name, in precedence order', () => {
    expect(decidingKinds(entries)).toEqual(['inline', 'privateEnv', 'publicEnv']);
  });
});

describe('definitionOf', () => {
  it('opens in-place variables and shows env files as path:line', () => {
    expect(definitionOf(source('inline', 'api.http', 4))).toEqual({ kind: 'open', file: 'api.http', line: 4 });
    expect(definitionOf(source('privateEnv', 'a/http-client.private.env.json', 3))).toEqual({ kind: 'location', text: 'a/http-client.private.env.json:3' });
    expect(definitionOf(source('publicEnv', 'http-client.env.json'))).toEqual({ kind: 'location', text: 'http-client.env.json' });
    expect(definitionOf(source('global'))).toBeNull();
    expect(definitionOf(null)).toBeNull();
  });
});

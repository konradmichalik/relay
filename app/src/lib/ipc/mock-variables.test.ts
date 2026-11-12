import { describe, expect, it } from 'vitest';
import { MOCK_FILES } from './mock-data';
import { type OverviewInput, mockOverview, mockReveal } from './mock-variables';

const input = (overrides: Partial<OverviewInput> = {}): OverviewInput => ({
  text: MOCK_FILES['auth.http'],
  file: 'auth.http',
  environment: 'local',
  globals: new Map(),
  trusted: false,
  saved: {},
  ...overrides,
});

describe('mockOverview', () => {
  it('lists env names with lines, masks private values and marks the missing ones', () => {
    const entries = mockOverview(input());

    expect(entries.map((entry) => entry.name)).toEqual(['host', 'password', 'token']);
    const [host, password, token] = entries;
    expect(host).toMatchObject({ value: '***', masked: true, used: true, source: { kind: 'privateEnv', line: 3 } });
    expect(host.overrides).toEqual([{ kind: 'publicEnv', file: 'http-client.env.json', environment: 'local', line: 3 }]);
    expect(password).toMatchObject({ value: '***', source: { kind: 'privateEnv', line: 4 } });
    expect(token).toMatchObject({ source: null, value: null, used: true });
  });

  it('knows globals, in-place variables, handler names and saved values', () => {
    const text = '@page = 2\n\n< {% request.variables.set("sig", "x"); %}\nGET {{host}}/{{page}}/{{sig}}\n';
    const entries = mockOverview(input({ text, globals: new Map([['token', 't-1'], ['page', '9']]), saved: { apiKey: 'k' } }));
    const byName = Object.fromEntries(entries.map((entry) => [entry.name, entry]));

    expect(byName.page).toMatchObject({ value: '2', source: { kind: 'inline', line: 1 }, overrides: [{ kind: 'global' }] });
    expect(byName.sig).toMatchObject({ value: null, source: { kind: 'preRequest' }, used: true });
    expect(byName.token).toMatchObject({ value: 't-1', source: { kind: 'global' }, used: false });
    expect(byName.apiKey).toMatchObject({ value: '***', masked: true, source: { kind: 'privateEnv' } });
  });

  it('is empty for the file names alone without an environment', () => {
    expect(mockOverview(input({ environment: null, text: '' }))).toEqual([]);
  });
});

describe('mockReveal', () => {
  it('returns the winning value only for a defined name', () => {
    expect(mockReveal(input(), 'password')).toBe('local-secret');
    expect(mockReveal(input(), 'host')).toBe('http://localhost:8787');
    expect(mockReveal(input(), 'token')).toBeNull();
  });
});

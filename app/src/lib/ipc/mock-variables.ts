// Variables screen of the IPC mock: every name the active file can see, built on `explainMock`.
// A stand-in for `relay_core::runner::variable_overview` (docs/ipc.md), good enough for the
// synthetic workspace, not a second implementation of it.
import type { VariableEntry, VariableSource } from './contract';
import { MOCK_PRIVATE_ENV, MOCK_PUBLIC_ENV } from './mock-data';
import { explainMock } from './mock-wave3';

const MASK = '***';
const PRIVATE_FILE = 'http-client.private.env.json';

export interface OverviewInput {
  /** Unsaved text of the active file, `''` without one. */
  text: string;
  /** Its path relative to the root, `''` without one. */
  file: string;
  environment: string | null;
  globals: Map<string, string>;
  trusted: boolean;
  /** Values saved with `savePrivateVariable` in this environment. */
  saved: Record<string, string>;
}

const rootOf = (name: string): string => name.replace(/^\$\./, '').split(/[.[]/)[0];

/** Line of `name` in `environment` of an env file written as 2-space JSON, as the mock files are. */
function envLine(values: Record<string, Record<string, string>>, environment: string, name: string): number | null {
  const lines = JSON.stringify(values, null, 2).split('\n');
  const start = lines.indexOf(`  ${JSON.stringify(environment)}: {`);
  if (start < 0) return null;
  const index = lines.findIndex((line, i) => i > start && line.startsWith(`    ${JSON.stringify(name)}:`));
  return index < 0 ? null : index + 1;
}

function withLine(source: VariableSource, name: string): VariableSource {
  if (source.environment === null) return source;
  if (source.kind === 'publicEnv') return { ...source, line: envLine(MOCK_PUBLIC_ENV, source.environment, name) };
  if (source.kind === 'privateEnv') return { ...source, line: envLine(MOCK_PRIVATE_ENV, source.environment, name) };
  return source;
}

function handlerNames(text: string): { variables: Set<string>; globals: Set<string> } {
  const variables = new Set<string>();
  const globals = new Set<string>();
  for (const [, code] of text.matchAll(/^<\s*\{%([\s\S]*?)%\}/gm)) {
    for (const [, call, single, double] of code.matchAll(/(request\.variables|client\.global)\.set\(\s*(?:'([^']*)'|"([^"]*)")/g)) {
      (call === 'request.variables' ? variables : globals).add(single ?? double);
    }
  }
  return { variables, globals };
}

const PLAIN = { file: null, environment: null, line: null };

export function mockOverview(input: OverviewInput): VariableEntry[] {
  const env = input.environment;
  const used = new Set(
    [...input.text.matchAll(/\{\{\s*([^}\s]+)\s*\}\}/g)].map(([, name]) => name).filter((name) => !name.startsWith('$') || name.startsWith('$.')).map(rootOf),
  );
  const handlers = handlerNames(input.text);
  const names = new Set([
    ...Object.keys(env === null ? {} : { ...MOCK_PUBLIC_ENV[env], ...MOCK_PRIVATE_ENV[env], ...input.saved }),
    ...input.globals.keys(),
    ...[...input.text.matchAll(/^@([^\s=]+)\s*=/gm)].map(([, name]) => name),
    ...handlers.variables,
    ...handlers.globals,
    ...used,
  ]);
  const base = input.text.endsWith('\n') || input.text === '' ? input.text : `${input.text}\n`;
  const offset = new TextEncoder().encode(base).length + 2;
  return [...names].sort().map((name) => {
    const explained = explainMock({ ...input, text: `${base}{{${name}}}`, offset, file: input.file });
    let info = explained ?? { name, value: null, masked: false, source: null, overrides: [], blockedByTrust: false };
    if (env !== null && name in input.saved && !['inline', 'global', 'privateEnv'].includes(info.source?.kind ?? '')) {
      const saved: VariableSource = { kind: 'privateEnv', file: PRIVATE_FILE, environment: env, line: null };
      info = { ...info, value: MASK, masked: true, source: saved, overrides: info.source ? [info.source, ...info.overrides] : [] };
    }
    if ((handlers.variables.has(name) || handlers.globals.has(name)) && info.source?.kind !== 'preRequest') {
      const chain = [info.source, ...info.overrides].filter((source) => source !== null);
      const at = handlers.variables.has(name) ? 0 : chain.findIndex((source) => source.kind !== 'inline');
      const position = at < 0 ? chain.length : at;
      const ordered = [...chain.slice(0, position), { kind: 'preRequest' as const, ...PLAIN }, ...chain.slice(position)];
      const decided = position === 0;
      info = { ...info, source: ordered[0], overrides: ordered.slice(1), value: decided ? null : info.value, masked: !decided && info.masked };
    }
    return {
      ...info,
      source: info.source && withLine(info.source, name),
      overrides: info.overrides.map((source) => withLine(source, name)),
      used: used.has(name),
    };
  });
}

/** The unmasked value of the winning source, as `reveal_variable` returns it. */
export function mockReveal(input: OverviewInput, name: string): string | null {
  const entry = mockOverview(input).find((candidate) => candidate.name === name);
  const env = input.environment ?? '';
  switch (entry?.source?.kind) {
    case 'privateEnv':
      return input.saved[name] ?? MOCK_PRIVATE_ENV[env]?.[name] ?? null;
    case 'publicEnv':
      return MOCK_PUBLIC_ENV[env]?.[name] ?? null;
    case 'global':
      return input.globals.get(name) ?? null;
    case 'inline':
      return new RegExp(`^@${name}\\s*=(.*)$`, 'm').exec(input.text)?.[1].trim() ?? null;
    default:
      return null;
  }
}

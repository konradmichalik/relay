// Wave 3 behaviour of the IPC mock: variable explanations, trust needs, the production pattern,
// cURL import and new files. Stand-ins for the core rules (docs/ipc.md), good enough for the
// synthetic workspace, not a second implementation of them.
import type { CurlImport, TrustNeeds, VariableInfo, VariableSource } from './contract';
import { MOCK_PRIVATE_ENV, MOCK_PUBLIC_ENV } from './mock-data';

const MASK = '***';
const DYNAMIC = new Set(['$uuid', '$random.uuid', '$timestamp', '$isoTimestamp', '$randomInt']);
const PUBLIC_FILE = 'http-client.env.json';
const PRIVATE_FILE = 'http-client.private.env.json';

export interface MockError {
  kind: string;
  message: string;
}

/** `prod|production|live` style: whole words, case-insensitive (relay_core `ProductionPattern`). */
export function parsePattern(pattern: string): ((environment: string) => boolean) | MockError {
  const words = pattern.split('|').map((word) => word.trim().toLowerCase());
  if (words.some((word) => word === '')) {
    return { kind: 'usage.invalid_production_pattern', message: `production pattern \`${pattern}\` contains an empty word; use words separated by \`|\`` };
  }
  const escaped = words.map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  const regex = new RegExp(`(^|[^\\p{L}\\p{N}])(${escaped.join('|')})(?=[^\\p{L}\\p{N}]|$)`, 'iu');
  return (environment) => regex.test(environment);
}

/** The `{{…}}` around byte `offset` of `text`, braces included or right after them. */
function referenceAt(text: string, offset: number): string | null {
  const encoder = new TextEncoder();
  for (const match of text.matchAll(/\{\{([^}]*)\}\}/g)) {
    const start = encoder.encode(text.slice(0, match.index)).length;
    const end = start + encoder.encode(match[0]).length;
    if (start <= offset && offset <= end) return match[1].trim();
  }
  return null;
}

function inlineSource(text: string, name: string, file: string): { value: string; source: VariableSource } | null {
  const lines = text.split('\n');
  const index = lines.findIndex((line) => new RegExp(`^@${name}\\s*=`).test(line));
  if (index < 0) return null;
  const value = lines[index].slice(lines[index].indexOf('=') + 1).trim();
  return { value, source: { kind: 'inline', file, environment: null, line: index + 1 } };
}

function plain(kind: VariableSource['kind']): VariableSource {
  return { kind, file: null, environment: null, line: null };
}

export interface ExplainInput {
  text: string;
  offset: number;
  /** Relative path of the file, for inline sources. */
  file: string;
  environment: string | null;
  globals: Map<string, string>;
  trusted: boolean;
}

/** Literal names the inline pre-request handlers of the block around `offset` set (`script::assigned_names`). */
function handlerNames(text: string, offset: number): { variables: Set<string>; globals: Set<string> } {
  const variables = new Set<string>();
  const globals = new Set<string>();
  const before = new TextDecoder().decode(new TextEncoder().encode(text).slice(0, offset));
  const start = before.lastIndexOf('\n###') + 1;
  const next = text.indexOf('\n###', before.length);
  const block = text.slice(start, next < 0 ? text.length : next);
  for (const [, code] of block.matchAll(/^<\s*\{%([\s\S]*?)%\}/gm)) {
    for (const [, call, single, double] of code.matchAll(/(request\.variables|client\.global)\.set\(\s*(?:'([^']*)'|"([^"]*)")/g)) {
      (call === 'request.variables' ? variables : globals).add(single ?? double);
    }
  }
  return { variables, globals };
}

/** Precedence as in relay-core: set by the pre-request handler (request variables), inline, set by the handler (globals), global, private env, public env. */
export function explainMock(input: ExplainInput): VariableInfo | null {
  const name = referenceAt(input.text, input.offset);
  if (name === null) return null;
  const info: VariableInfo = { name, value: null, masked: false, source: null, overrides: [], blockedByTrust: false };
  if (name.startsWith('$env.')) {
    return { ...info, source: plain('processEnv'), blockedByTrust: !input.trusted, value: input.trusted ? MASK : null, masked: input.trusted };
  }
  if (name.startsWith('$')) return DYNAMIC.has(name) ? { ...info, source: plain('dynamic') } : info;
  const env = input.environment;
  const privateValues = env === null ? {} : (MOCK_PRIVATE_ENV[env] ?? {});
  const publicValues = env === null ? {} : (MOCK_PUBLIC_ENV[env] ?? {});
  const envSource = (kind: 'privateEnv' | 'publicEnv', file: string) => ({ kind, file, environment: env, line: null });
  const handler = handlerNames(input.text, input.offset);
  const root = name.split(/[.[]/)[0];
  const setByHandler = (set: Set<string>) => (set.has(root) ? { value: null, source: plain('preRequest') } : null);
  const candidates: { value: string | null; source: VariableSource }[] = [
    setByHandler(handler.variables),
    inlineSource(input.text, name, input.file),
    handler.variables.has(root) ? null : setByHandler(handler.globals),
    input.globals.has(name) ? { value: input.globals.get(name) ?? '', source: plain('global') } : null,
    name in privateValues ? { value: privateValues[name], source: envSource('privateEnv', PRIVATE_FILE) } : null,
    name in publicValues ? { value: publicValues[name], source: envSource('publicEnv', PUBLIC_FILE) } : null,
  ].filter((candidate) => candidate !== null);
  const [winner, ...rest] = candidates;
  if (!winner) return info;
  const secret = winner.source.kind === 'privateEnv' || (winner.value !== null && Object.values(privateValues).includes(winner.value));
  return {
    ...info,
    value: secret ? MASK : winner.value,
    masked: secret,
    source: winner.source,
    overrides: rest.map((candidate) => candidate.source),
  };
}

/** `$env.NAME` uses and `<`, `> file.js`, `>>` paths that leave the folder, from all files. */
export function mockTrustNeeds(texts: string[], trusted: boolean): TrustNeeds {
  const envNames = new Set<string>();
  const outsidePaths = new Set<string>();
  for (const text of texts) {
    for (const match of text.matchAll(/\{\{\s*\$env\.([^}\s]+)\s*\}\}/g)) envNames.add(match[1]);
    for (const match of text.matchAll(/^(?:<|>>!?|>)\s+(\S+)\s*$/gm)) {
      const path = match[1];
      if (path.startsWith('../') || path.startsWith('/')) outsidePaths.add(path);
    }
  }
  return { trusted, envNames: [...envNames].sort(), outsidePaths: [...outsidePaths].sort() };
}

/** Splits like a POSIX shell for the simple cases: quotes and backslash line continuations. */
function words(command: string): string[] {
  const tokens = command.replace(/\\\r?\n/g, ' ').match(/'[^']*'|"(?:\\.|[^"])*"|\S+/g) ?? [];
  return tokens.map((token) => (/^['"]/.test(token) ? token.slice(1, -1) : token));
}

/** `relay import curl` in miniature: `-X`, `-H`, `-d`/`--data*`/`--json` and the URL. */
export function mockImportCurl(command: string): CurlImport {
  const [program, ...args] = words(command.trim());
  if (program !== 'curl') return { ok: false, message: 'not a curl command: it has to start with `curl`' };
  let method: string | null = null;
  let url: string | null = null;
  const headers: string[] = [];
  const data: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (arg === '-X' || arg === '--request') method = args[++i] ?? null;
    else if (arg === '-H' || arg === '--header') headers.push(args[++i] ?? '');
    else if (['-d', '--data', '--data-raw', '--data-binary', '--json'].includes(arg)) data.push(args[++i] ?? '');
    else if (!arg.startsWith('-')) url = arg;
  }
  if (url === null) return { ok: false, message: 'the curl command has no URL' };
  const hasType = headers.some((header) => /^content-type\s*:/i.test(header));
  if (data.length > 0 && !hasType) headers.push('Content-Type: application/x-www-form-urlencoded');
  const head = [`### Imported from curl`, `${method ?? (data.length > 0 ? 'POST' : 'GET')} ${url}`, ...headers];
  const body = data.length > 0 ? `\n${data.join('&')}\n` : '';
  return { ok: true, text: `${head.join('\n')}\n${body}` };
}

/** Same rules as `createFile` in `src-tauri/src/files.rs`. */
export function checkNewFile(relative: string, exists: (relative: string) => boolean): MockError | null {
  if (!/\.(http|rest)$/.test(relative) || /(^|\/)\.(http|rest)$/.test(relative)) {
    return { kind: 'usage.invalid_file_name', message: `${relative} is not a .http or .rest file` };
  }
  if (relative.startsWith('/') || relative.split('/').includes('..')) {
    return { kind: 'resolve.path_outside_workspace', message: `${relative} is outside the open folder` };
  }
  if (exists(relative)) return { kind: 'usage.file_exists', message: `${relative} already exists` };
  return null;
}

// Matching for the command palette: substring first, letters in order as a fallback. Small on
// purpose; a workspace has hundreds of entries, not millions.

export type PaletteGroup = 'request' | 'endpoint' | 'command' | 'variable';

export interface ParsedQuery {
  /** `null` searches every group. */
  group: PaletteGroup | null;
  text: string;
}

const PREFIXES: Record<string, PaletteGroup> = { '>': 'command', '#': 'request', '/': 'endpoint', $: 'variable' };
const BOUNDARY = /[\s/._#:?&=-]/;

export function parseQuery(raw: string): ParsedQuery {
  const trimmed = raw.trimStart();
  const group = PREFIXES[trimmed.charAt(0)] ?? null;
  return { group, text: (group ? trimmed.slice(1) : trimmed).trim() };
}

/** Higher is better; `null` when `query` does not match. Every substring beats every fallback. */
export function matchScore(query: string, target: string): number | null {
  const needle = query.toLowerCase();
  if (needle === '') {
    return 0;
  }
  const haystack = target.toLowerCase();
  const at = haystack.indexOf(needle);
  if (at === 0) {
    return 3000 - haystack.length;
  }
  if (at > 0) {
    return (BOUNDARY.test(haystack[at - 1]) ? 2000 : 1000) - at;
  }
  let from = 0;
  let gaps = 0;
  for (const char of needle) {
    const found = haystack.indexOf(char, from);
    if (found < 0) {
      return null;
    }
    gaps += from === 0 ? 0 : found - from;
    from = found + 1;
  }
  return Math.max(1, 500 - gaps);
}

/** Every word of `query` has to match one of `fields`; the score is the sum of each word's best. */
export function scoreFields(query: string, fields: readonly string[]): number | null {
  let total = 0;
  for (const word of query.split(/\s+/).filter((w) => w !== '')) {
    const scores = fields.map((field) => matchScore(word, field)).filter((s) => s !== null);
    if (scores.length === 0) {
      return null;
    }
    total += Math.max(...scores);
  }
  return total;
}

// Path templates in the view: which documented path a typed URL path belongs to. The real matching
// runs in the core (`Spec::match_request`); this small copy serves completion while a request is
// being typed, before it has a match, and the mock. Same ranking idea: literal beats parameter.
import type { SpecEndpoint } from '../ipc/spec-contract';

export function segments(path: string): string[] {
  return path.split('/').filter((segment) => segment !== '');
}

/** Literal segments score 2, mixed ones (`{id}.json`) 1, plain parameters 0; `null` when no match. */
export function templateScore(template: string, path: string): number[] | null {
  const expected = segments(template);
  const actual = segments(path);
  if (expected.length !== actual.length) return null;
  const scores: number[] = [];
  for (let i = 0; i < expected.length; i++) {
    const part = expected[i];
    if (!part.includes('{')) {
      if (part !== actual[i]) return null;
      scores.push(2);
    } else if (/^\{[^}]+\}$/.test(part)) {
      scores.push(0);
    } else {
      const pattern = new RegExp(`^${part.split(/\{[^}]+\}/).map(escape).join('.+')}$`);
      if (!pattern.test(actual[i])) return null;
      scores.push(1);
    }
  }
  return scores;
}

function escape(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function compare(a: number[], b: number[]): number {
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] !== b[i]) return a[i] - b[i];
  }
  return 0;
}

/** The best endpoints for `method` and `path`, several when they rank the same. */
export function bestEndpoints(endpoints: readonly SpecEndpoint[], method: string, path: string): SpecEndpoint[] {
  let best: number[] | null = null;
  let found: SpecEndpoint[] = [];
  for (const endpoint of endpoints) {
    if (endpoint.method !== method.toUpperCase()) continue;
    const score = templateScore(endpoint.path, path);
    if (!score) continue;
    const order = best === null ? 1 : compare(score, best);
    if (order > 0) {
      best = score;
      found = [endpoint];
    } else if (order === 0) {
      found.push(endpoint);
    }
  }
  return found;
}

/**
 * The path part of a request URL as written: after `scheme://host`, or after a leading `{{var}}`
 * that stands for the base URL. Query and fragment are cut off.
 */
export function pathOfUrl(url: string): string {
  let rest = url.trim();
  const scheme = /^[a-z][a-z0-9+.-]*:\/\/[^/?#]*/i.exec(rest);
  if (scheme) {
    rest = rest.slice(scheme[0].length);
  } else {
    const base = /^\{\{[^}]*\}\}/.exec(rest);
    if (base) rest = rest.slice(base[0].length);
    else if (!rest.startsWith('/')) rest = rest.replace(/^[^/?#]*/, '');
  }
  return rest.replace(/[?#].*$/, '');
}

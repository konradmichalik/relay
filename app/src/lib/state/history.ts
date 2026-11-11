// History key of a request (M2-08).

/**
 * The `file#key` id of a request (docs/output-schema.md), also the history key. `RequestOutline.key`
 * is a name or `#3`; a positional key already carries its `#`.
 */
export function requestId(relative: string, key: string): string {
  return key.startsWith('#') ? `${relative}${key}` : `${relative}#${key}`;
}

// Where the cursor is in a JSON body that is still being typed: the key path of the enclosing
// containers and whether a key or a value comes next. A tolerant scanner instead of a parser,
// because the body is incomplete while completion runs (`{"user": "x", "pa|`).

export interface JsonCursor {
  /** Keys and indices from the body root to the container the cursor is in. */
  path: (string | number)[];
  /** `key`: inside an object where a key belongs; `value`: after `"key":`. */
  position: 'key' | 'value';
  /** The key whose value is being typed (`value` only). */
  key: string | null;
  /** Keys already present in the enclosing object, so completion does not offer them again. */
  present: string[];
  /** Offset in `before` where the word being typed starts (an opening quote included). */
  from: number;
}

interface Frame {
  kind: 'object' | 'array';
  /** The key or index this container hangs under in its parent; `null` for the root. */
  parentKey: string | number | null;
  /** Object: the key whose value is open; array: the index of the current element. */
  key: string | number | null;
  keys: string[];
  /** Object: a key was read and `:` seen, so the next token is a value. */
  afterColon: boolean;
  lastKey: string | null;
}

/** `before` is the body text up to the cursor; `null` when the cursor is not inside the JSON. */
export function jsonCursor(before: string): JsonCursor | null {
  const stack: Frame[] = [];
  let i = 0;
  let tokenStart = before.length;
  while (i < before.length) {
    const char = before[i];
    if (char === '"') {
      const end = stringEnd(before, i);
      if (end === null) {
        tokenStart = i;
        break;
      }
      const top = stack[stack.length - 1];
      if (top?.kind === 'object' && !top.afterColon) {
        top.lastKey = JSON.parse(before.slice(i, end + 1)) as string;
      }
      i = end + 1;
      continue;
    }
    const top = stack[stack.length - 1];
    if (char === '{' || char === '[') {
      const parentKey = top ? (top.kind === 'object' ? top.lastKey : top.key) : null;
      stack.push({ kind: char === '{' ? 'object' : 'array', parentKey, key: char === '[' ? 0 : null, keys: [], afterColon: false, lastKey: null });
    } else if (char === '}' || char === ']') {
      stack.pop();
      const parent = stack[stack.length - 1];
      if (parent?.kind === 'object') parent.afterColon = true;
    } else if (char === ':' && top?.kind === 'object') {
      top.afterColon = true;
      if (top.lastKey !== null) top.keys.push(top.lastKey);
    } else if (char === ',' && top) {
      if (top.kind === 'object') {
        top.afterColon = false;
        top.lastKey = null;
      } else {
        top.key = (top.key as number) + 1;
      }
    }
    i++;
  }
  if (stack.length === 0) return null;
  if (tokenStart === before.length) {
    // An unquoted word being typed (`tr`, `12`): it starts after the last delimiter.
    const word = /[\w.-]*$/.exec(before);
    tokenStart = before.length - (word?.[0].length ?? 0);
  }
  const path = stack
    .slice(1)
    .map((frame) => frame.parentKey)
    .filter((key): key is string | number => key !== null);
  const top = stack[stack.length - 1];
  if (top.kind === 'array') {
    return { path: [...path, top.key as number], position: 'value', key: null, present: [], from: tokenStart };
  }
  if (top.afterColon) {
    return { path, position: 'value', key: top.lastKey, present: top.keys, from: tokenStart };
  }
  return { path, position: 'key', key: null, present: top.keys, from: tokenStart };
}

/** Index of the closing quote of the string starting at `start`, `null` when it is not closed. */
function stringEnd(text: string, start: number): number | null {
  for (let i = start + 1; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '"') return i;
    else if (text[i] === '\n') return null;
  }
  return null;
}

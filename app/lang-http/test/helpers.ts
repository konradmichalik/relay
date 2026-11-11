import { IterMode, type Tree, type TreeCursor } from '@lezer/common';
import { parser } from '../src/index.js';

export const parse = (text: string): Tree => parser.parse(text);

/** Compact tree notation of the outer .http tree, e.g. `Request(RequestLine(...))`. */
export function shape(text: string): string {
  const render = (cursor: TreeCursor): string => {
    const name = cursor.type.isError ? '⚠' : cursor.name;
    const children: string[] = [];
    if (cursor.firstChild()) {
      do children.push(render(cursor));
      while (cursor.nextSibling());
      cursor.parent();
    }
    return children.length ? `${name}(${children.join(',')})` : name;
  };
  const cursor = parse(text).cursor(IterMode.IgnoreMounts);
  const top: string[] = [];
  if (cursor.firstChild()) {
    do top.push(render(cursor));
    while (cursor.nextSibling());
  }
  return top.join(',');
}

/** Text of every node with the given name, outer tree only. */
export function texts(text: string, name: string): string[] {
  const found: string[] = [];
  parse(text).iterate({
    mode: IterMode.IgnoreMounts,
    enter: (node) => {
      if (node.name === name) found.push(text.slice(node.from, node.to));
    },
  });
  return found;
}

/** Number of error nodes, by default including nested JSON/JS trees. */
export function errorCount(tree: Tree, nested = true): number {
  let count = 0;
  tree.iterate({
    mode: nested ? undefined : IterMode.IgnoreMounts,
    enter: (node) => {
      if (node.type.isError) count++;
    },
  });
  return count;
}

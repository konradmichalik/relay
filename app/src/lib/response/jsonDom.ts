// Renders highlighted JSON straight into the DOM. A 256 KB body is about 36,000 segments: one
// Svelte block per segment took over 200 ms to first paint, laying out all lines at once about
// 140 ms (docs/benchmarks.md, M2-14). Blocks of lines with `content-visibility: auto` let the
// browser skip layout and paint of everything off screen while the text stays in the DOM.
import type { Attachment } from 'svelte/attachments';
import type { JsonSegment } from './format';

export const LINES_PER_BLOCK = 200;

export interface JsonBlock {
  lines: number;
  segments: JsonSegment[];
}

/** Splits the segments into blocks of `LINES_PER_BLOCK` lines; the newline between two blocks is dropped. */
export function jsonBlocks(segments: JsonSegment[], linesPerBlock = LINES_PER_BLOCK): JsonBlock[] {
  const blocks: JsonBlock[] = [];
  let current: JsonBlock = { lines: 1, segments: [] };
  for (const segment of segments) {
    if (segment.kind !== 'plain' || !segment.text.includes('\n')) {
      current.segments.push(segment);
      continue;
    }
    const parts = segment.text.split('\n');
    let pending = parts[0];
    for (const part of parts.slice(1)) {
      if (current.lines === linesPerBlock) {
        if (pending) current.segments.push({ kind: 'plain', text: pending });
        blocks.push(current);
        current = { lines: 1, segments: [] };
        pending = part;
      } else {
        pending += '\n' + part;
        current.lines += 1;
      }
    }
    if (pending) current.segments.push({ kind: 'plain', text: pending });
  }
  blocks.push(current);
  return blocks;
}

function append(parent: Node, segment: JsonSegment): void {
  if (segment.kind === 'plain') {
    parent.appendChild(document.createTextNode(segment.text));
    return;
  }
  const span = document.createElement('span');
  span.className = segment.kind;
  span.textContent = segment.text;
  parent.appendChild(span);
}

/** Fills the element with the segments; text goes in as text nodes, never as markup. */
export function jsonTokens(segments: JsonSegment[]): Attachment<HTMLElement> {
  return (node) => {
    const fragment = document.createDocumentFragment();
    for (const block of jsonBlocks(segments)) {
      const element = document.createElement('span');
      element.className = 'json-block';
      element.style.setProperty('--lines', String(block.lines));
      for (const segment of block.segments) {
        append(element, segment);
      }
      fragment.appendChild(element);
    }
    node.replaceChildren(fragment);
  };
}

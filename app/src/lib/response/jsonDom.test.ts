// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { formatJson, type JsonSegment } from './format';
import { jsonBlocks, jsonTokens } from './jsonDom';

const text = (segments: JsonSegment[]): string => segments.map((segment) => segment.text).join('');

describe('jsonBlocks', () => {
  const pretty = formatJson(JSON.stringify({ items: Array.from({ length: 30 }, (_, id) => ({ id })) }), true)!.value;
  const lines = text(pretty).split('\n');

  it('cuts the text into blocks of whole lines', () => {
    const blocks = jsonBlocks(pretty, 10);

    expect(blocks.map((block) => text(block.segments).split('\n'))).toEqual(
      Array.from({ length: Math.ceil(lines.length / 10) }, (_, index) => lines.slice(index * 10, index * 10 + 10)),
    );
  });

  it('counts the lines of every block', () => {
    const blocks = jsonBlocks(pretty, 10);

    expect(blocks.map((block) => block.lines)).toEqual(blocks.map((block) => text(block.segments).split('\n').length));
    expect(blocks.reduce((sum, block) => sum + block.lines, 0)).toBe(lines.length);
  });

  it('keeps short JSON in one block', () => {
    const short = formatJson('{"a":1}', true)!.value;

    expect(jsonBlocks(short)).toEqual([{ lines: 3, segments: short }]);
  });
});

describe('jsonTokens', () => {
  it('renders markup in the body as text, with the token kinds as classes', () => {
    const node = document.createElement('pre');
    jsonTokens(formatJson('{"<b>key</b>":"<img src=x onerror=alert(1)>"}', true)!.value)(node);

    expect(node.querySelector('b, img')).toBeNull();
    expect(node.querySelector('.key')?.textContent).toBe('"<b>key</b>"');
    expect(node.querySelector('.string')?.textContent).toBe('"<img src=x onerror=alert(1)>"');
    expect(node.textContent).toBe('{\n  "<b>key</b>": "<img src=x onerror=alert(1)>"\n}');
  });

  it('replaces what was rendered before', () => {
    const node = document.createElement('pre');
    jsonTokens(formatJson('[1]', true)!.value)(node);
    jsonTokens(formatJson('[2]', true)!.value)(node);

    expect(node.textContent).toBe('[\n  2\n]');
  });
});

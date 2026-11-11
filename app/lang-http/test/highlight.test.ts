import { highlightTree, tagHighlighter, tags as t } from '@lezer/highlight';
import { describe, expect, test } from 'vitest';
import { httpTags } from '../src/index.js';
import { parse } from './helpers.js';

const highlighter = tagHighlighter([
  { tag: httpTags.readMethod, class: 'read' },
  { tag: httpTags.writeMethod, class: 'write' },
  { tag: httpTags.destructiveMethod, class: 'destructive' },
  { tag: t.special(t.variableName), class: 'var' },
  { tag: t.definition(t.variableName), class: 'def' },
  { tag: t.url, class: 'url' },
  { tag: t.propertyName, class: 'prop' },
  { tag: t.string, class: 'str' },
  { tag: t.number, class: 'num' },
  { tag: t.keyword, class: 'kw' },
  { tag: t.lineComment, class: 'comment' },
  { tag: t.heading, class: 'title' },
]);

/** `[text, class]` for every highlighted range. */
function spans(text: string): [string, string][] {
  const out: [string, string][] = [];
  highlightTree(parse(text), highlighter, (from, to, cls) => out.push([text.slice(from, to), cls]));
  return out;
}

describe('highlighting', () => {
  test('methods get their tier, variables their own class inside URLs', () => {
    expect(spans('DELETE {{host}}/loans/{{id}}\n')).toEqual([
      ['DELETE', 'destructive'],
      ['{{host}}', 'var'],
      ['/loans/', 'url'],
      ['{{id}}', 'var'],
    ]);
    expect(spans('POST /x')[0]).toEqual(['POST', 'write']);
    expect(spans('HEAD /x')[0]).toEqual(['HEAD', 'read']);
  });

  test('header names, values with variables, titles and comments', () => {
    expect(spans('### Me\n# who am I\nGET /me\nAuthorization: Bearer {{token}}\n')).toEqual([
      ['Me', 'title'],
      ['# who am I', 'comment'],
      ['GET', 'read'],
      ['/me', 'url'],
      ['Authorization', 'prop'],
      ['{{token}}', 'var'],
    ]);
  });

  test('JSON body is highlighted as JSON, variables inside strings stay variables', () => {
    const result = spans('POST /x\n\n{"user": "{{user}}", "n": 3}\n');
    expect(result).toEqual([
      ['POST', 'write'],
      ['/x', 'url'],
      ['"user"', 'prop'],
      ['"', 'str'],
      ['{{user}}', 'var'],
      ['"', 'str'],
      ['"n"', 'prop'],
      ['3', 'num'],
    ]);
  });

  test('a variable as a bare JSON value keeps the variable class', () => {
    expect(spans('POST /x\n\n{"n": {{n}}}\n')).toContainEqual(['{{n}}', 'var']);
  });

  test('a body that does not start with { or [ is plain text', () => {
    expect(spans('POST /x\n\nname=a&"x"=1\n')).toEqual([['POST', 'write'], ['/x', 'url']]);
  });

  test('handler blocks are highlighted as JavaScript', () => {
    const result = spans('GET /x\n\n> {%\n  const ok = response.status === 200;\n%}\n');
    expect(result).toContainEqual(['const', 'kw']);
  });

  test('in-place variable definitions', () => {
    expect(spans('@host = https://a.test\n')).toEqual([['@host', 'def']]);
  });
});

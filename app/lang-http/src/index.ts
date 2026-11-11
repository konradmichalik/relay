import { javascriptLanguage } from '@codemirror/lang-javascript';
import { jsonLanguage } from '@codemirror/lang-json';
import { LanguageSupport, LRLanguage } from '@codemirror/language';
import { parseMixed, type Input, type SyntaxNodeRef } from '@lezer/common';
import { parser as baseParser } from './parser.js';
import * as T from './parser.terms.js';

export { httpTags } from './highlight.js';

/**
 * Heuristic: a body is JSON when it starts with `{` or `[`. The grammar
 * cannot read the Content-Type header at that point, and a body that only
 * looks like JSON costs nothing worse than odd colours.
 */
function startsLikeJson(input: Input, node: SyntaxNodeRef): boolean {
  const first = input.read(node.from, Math.min(node.to, node.from + 1));
  return first === '{' || first === '[';
}

const nestLanguages = parseMixed((node, input) => {
  if (node.type.id === T.ScriptCode) return { parser: javascriptLanguage.parser };
  if (node.type.id === T.Body && startsLikeJson(input, node)) {
    // Overlay only the text parts, so `{{variables}}` and `< file` lines
    // stay nodes of the outer tree and keep their own highlighting.
    return { parser: jsonLanguage.parser, overlay: (child) => child.type.id === T.BodyText };
  }
  return null;
});

export const parser = baseParser.configure({ wrap: nestLanguages });

export const httpLanguage = LRLanguage.define({
  name: 'http',
  parser,
  languageData: { commentTokens: { line: '#' } },
});

export function http(): LanguageSupport {
  return new LanguageSupport(httpLanguage);
}

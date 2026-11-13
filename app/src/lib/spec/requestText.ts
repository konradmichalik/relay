// "Create request" from an operation (concept §7.4, palette ⌥↵): ordinary `.http` text, no
// annotations, so the file stays portable to IntelliJ and ijhttp.
import type { OperationDocs } from '../ipc/spec-contract';
import { exampleBody, jsonContent } from './schema';

export const REQUEST_LINE = /^\s*([A-Z]+)\s+(\S+)/;

/** `{id}` becomes `{{id}}`: a variable to fill in, where literal braces would be sent as is. */
export function requestPath(template: string): string {
  return template.replace(/\{([^{}]+)\}/g, '{{$1}}');
}

/** The base URL the file's requests already use: a leading `{{var}}` or `scheme://host`. */
export function baseOf(text: string): string {
  for (const line of text.split('\n')) {
    const url = REQUEST_LINE.exec(line)?.[2];
    if (!url) continue;
    const base = /^\{\{[^}]+\}\}|^[a-z][a-z0-9+.-]*:\/\/[^/?#\s]*/i.exec(url);
    if (base) return base[0];
  }
  return '';
}

/** A blank request for "New request": the base URL the file already uses, else a placeholder host. */
export function blankRequestText(base: string): string {
  return `### New request\nGET ${base || 'https://example.com'}/\n`;
}

export function requestText(docs: OperationDocs, base: string): string {
  const query = docs.parameters
    .filter((parameter) => parameter.in === 'query' && parameter.required)
    .map((parameter) => `${parameter.name}={{${parameter.name}}}`);
  const url = `${base}${requestPath(docs.path)}${query.length > 0 ? `?${query.join('&')}` : ''}`;
  const lines = [`### ${docs.summary ?? `${docs.method} ${docs.path}`}`, `${docs.method} ${url}`];
  const media = docs.requestBody ? jsonContent(docs.requestBody.content) : null;
  if (media) lines.push(`Content-Type: ${media.mediaType === '*/*' ? 'application/json' : media.mediaType}`);
  if (media) lines.push('', JSON.stringify(exampleBody(media), null, 2));
  return `${lines.join('\n')}\n`;
}

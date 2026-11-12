// Completion from the specs (concept §7.4): endpoints on the request line, query parameters and
// their values, JSON body keys and enum values. The operation is the block's match, or, while a
// request is still being typed, the endpoint its method and path point at.
import { autocompletion, type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import { Facet, type EditorState, type Extension } from '@codemirror/state';
import { t } from '../i18n';
import type { OperationDocs, OperationRef, SpecEndpoint } from '../ipc/spec-contract';
import { jsonCursor } from '../spec/jsonContext';
import { baseOf, requestPath } from '../spec/requestText';
import { childSchema, enumOf, fieldAt, jsonContent, objectShape, typeLabel } from '../spec/schema';
import { bestEndpoints, pathOfUrl } from '../spec/templates';
import type { EditorSpec } from '../views';
import { requestAt, type CharSpan } from './blocks';
import { requestSpansOf } from './requestBlocks';

export const specSource = Facet.define<EditorSpec | null, EditorSpec | null>({
  combine: (values) => values[0] ?? null,
});

const REQUEST_LINE = /^\s*([A-Z]+)\s+(\S+)/;

/** What the text before the cursor on a request line asks for. */
export type LineContext =
  | { kind: 'method'; from: number }
  | { kind: 'path'; method: string; from: number }
  | { kind: 'query'; method: string; url: string; from: number; name: string | null }
  | null;

export function lineContext(before: string): LineContext {
  if (/^[A-Za-z]*$/.test(before)) return { kind: 'method', from: 0 };
  const request = /^([A-Z]+)(\s+)(\S*)$/.exec(before);
  if (!request) return null;
  const [, method, gap, url] = request;
  const urlFrom = method.length + gap.length;
  const query = url.indexOf('?');
  if (query >= 0) {
    const pair = url.slice(Math.max(url.lastIndexOf('&'), query) + 1);
    const equals = pair.indexOf('=');
    const pairFrom = urlFrom + url.length - pair.length;
    return equals >= 0
      ? { kind: 'query', method, url, from: pairFrom + equals + 1, name: pair.slice(0, equals) }
      : { kind: 'query', method, url, from: pairFrom, name: null };
  }
  const prefix = url.length - pathOfUrl(url).length;
  return { kind: 'path', method, from: urlFrom + prefix };
}

const toRef = (endpoint: SpecEndpoint): OperationRef => ({ specId: endpoint.specId, method: endpoint.method, path: endpoint.path });

function operationFor(spec: EditorSpec, span: CharSpan | null, method: string, url: string): OperationRef | null {
  const match = span ? spec.matches.find((candidate) => candidate.index === span.index) : undefined;
  if (match?.kind === 'matched') return toRef(match.operation);
  const best = bestEndpoints(spec.endpoints, method, pathOfUrl(url));
  return best.length === 1 ? toRef(best[0]) : null;
}

function describe(value: unknown): string {
  return typeof value === 'string' ? value : JSON.stringify(value);
}

function endpointOptions(endpoints: readonly SpecEndpoint[], method: string | null, base: string): Completion[] {
  return endpoints
    .filter((endpoint) => method === null || endpoint.method === method)
    .map((endpoint) =>
      method === null
        ? {
            label: `${endpoint.method} ${endpoint.path}`,
            detail: endpoint.summary ?? undefined,
            apply: `${endpoint.method} ${base}${requestPath(endpoint.path)}`,
            type: 'function',
            boost: endpoint.deprecated ? -1 : 0,
          }
        : {
            label: endpoint.path,
            detail: endpoint.summary ?? undefined,
            apply: requestPath(endpoint.path),
            type: 'function',
            boost: endpoint.deprecated ? -1 : 0,
          },
    );
}

function queryOptions(docs: OperationDocs, name: string | null): Completion[] {
  const query = docs.parameters.filter((parameter) => parameter.in === 'query');
  if (name === null) {
    return query.map((parameter) => ({
      label: parameter.name,
      detail: [parameter.schema ? typeLabel(parameter.schema, parameter.schema) : null, t(parameter.required ? 'spec.hover.required' : 'spec.hover.optional')]
        .filter(Boolean)
        .join(' · '),
      info: parameter.description ?? undefined,
      apply: `${parameter.name}=`,
      type: 'property',
    }));
  }
  const parameter = query.find((candidate) => candidate.name === name);
  const values = parameter ? (parameter.enum.length > 0 ? parameter.enum : parameter.schema ? enumOf(parameter.schema, parameter.schema) : []) : [];
  return values.map((value) => ({ label: describe(value), type: 'enum' }));
}

function bodyOptions(docs: OperationDocs, before: string): { from: number; options: Completion[] } | null {
  const media = docs.requestBody ? jsonContent(docs.requestBody.content) : null;
  const cursor = jsonCursor(before);
  if (!media?.schema || !cursor) return null;
  const root = media.schema;
  if (cursor.position === 'key') {
    let target: typeof root | null = root;
    for (const step of cursor.path) target = target && childSchema(target, root, step);
    const shape = target && objectShape(target, root);
    if (!shape) return null;
    // After an opening quote the option is matched against the letters only, and closes the key.
    const quoted = before[cursor.from] === '"';
    const options = Object.entries(shape.properties)
      .filter(([key]) => !cursor.present.includes(key))
      .map(([key, schema]): Completion => {
        const found = fieldAt(target!, root, [key]);
        const required = shape.required.includes(key);
        return {
          label: key,
          detail: `${typeLabel(schema, root)} · ${t(required ? 'spec.hover.required' : 'spec.hover.optional')}`,
          info: found?.kind === 'field' ? (found.info.description ?? undefined) : undefined,
          apply: quoted ? `${key}": ` : `"${key}": `,
          type: 'property',
          boost: required ? 1 : 0,
        };
      });
    return { from: quoted ? cursor.from + 1 : cursor.from, options };
  }
  const path = cursor.key === null ? cursor.path : [...cursor.path, cursor.key];
  let target: typeof root | null = root;
  for (const step of path) target = target && childSchema(target, root, step);
  if (!target) return null;
  const values = enumOf(target, root);
  const shown = values.length > 0 ? values : typeLabel(target, root).startsWith('boolean') ? [true, false] : [];
  return { from: cursor.from, options: shown.map((value) => ({ label: JSON.stringify(value), type: 'enum' })) };
}

/**
 * The request line of the block around line `number`, read from the text rather than the
 * outline, so a block typed a moment ago is found before the next outline arrives.
 */
function requestLineAbove(state: EditorState, number: number): { number: number; method: string; url: string } | null {
  for (let above = number; above >= 1; above--) {
    const text = state.doc.line(above).text;
    if (text.trim().startsWith('###')) return null;
    const request = REQUEST_LINE.exec(text);
    if (request && startsBlock(state, above)) return { number: above, method: request[1], url: request[2] };
  }
  return null;
}

/** Start of the body below request line `number`: after the first blank line. */
function bodyStart(state: EditorState, number: number): number | null {
  const doc = state.doc;
  for (let next = number + 1; next <= doc.lines; next++) {
    const line = doc.line(next);
    if (line.text.trim().startsWith('###')) return null;
    if (line.text.trim() === '') return line.to + 1;
  }
  return null;
}

/**
 * Whether only blank and comment lines stand between line `number` and a `###` separator (or the
 * file start): a request being typed in a new block, before the next outline knows it.
 */
function startsBlock(state: EditorState, number: number): boolean {
  for (let above = number - 1; above >= 1; above--) {
    const text = state.doc.line(above).text.trim();
    if (text.startsWith('###')) return true;
    if (text !== '' && !text.startsWith('#') && !text.startsWith('//')) return false;
  }
  return true;
}

export async function specCompletionSource(context: CompletionContext): Promise<CompletionResult | null> {
  const spec = context.state.facet(specSource);
  if (!spec || spec.endpoints.length === 0) return null;
  const { state, pos } = context;
  const line = state.doc.lineAt(pos);
  const span = requestAt(requestSpansOf(state), pos);
  const spanLine = span !== null && state.doc.lineAt(span.requestFrom).number === line.number;
  const onRequestLine = spanLine || startsBlock(state, line.number);
  if (onRequestLine) {
    const lineCtx = lineContext(line.text.slice(0, pos - line.from));
    if (!lineCtx) return null;
    if (lineCtx.kind === 'method') {
      if (pos === line.from && !context.explicit) return null;
      return { from: line.from, options: endpointOptions(spec.endpoints, null, baseOf(state.doc.toString())), validFor: /^[A-Za-z]*$/ };
    }
    if (lineCtx.kind === 'path') {
      return { from: line.from + lineCtx.from, options: endpointOptions(spec.endpoints, lineCtx.method, ''), validFor: /^[\w/{}.~-]*$/ };
    }
    const ref = operationFor(spec, spanLine ? span : null, lineCtx.method, lineCtx.url);
    const docs = ref && (await spec.docs(ref));
    if (!docs || context.aborted) return null;
    return { from: line.from + lineCtx.from, options: queryOptions(docs, lineCtx.name), validFor: /^[\w.-]*$/ };
  }
  const request = requestLineAbove(state, line.number);
  const start = request && bodyStart(state, request.number);
  if (!request || start === null || start > pos) return null;
  // The block's match counts only while the outline still agrees on its request line.
  const sameBlock = span !== null && state.doc.lineAt(span.requestFrom).number === request.number;
  const ref = operationFor(spec, sameBlock ? span : null, request.method, request.url);
  const docs = ref && (await spec.docs(ref));
  if (!docs || context.aborted) return null;
  const body = bodyOptions(docs, state.sliceDoc(start, pos));
  return body && { from: start + body.from, options: body.options, validFor: /^"?[\w-]*"?$/ };
}

export function specCompletion(): Extension {
  return autocompletion({ override: [specCompletionSource], icons: false });
}

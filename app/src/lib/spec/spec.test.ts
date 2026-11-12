import { describe, expect, it } from 'vitest';
import type { JsonSchema, SpecEndpoint, SpecResponse } from '../ipc/spec-contract';
import { exampleBody, fieldAt, jsonContent, objectShape, responseFor, typeLabel } from './schema';
import { jsonCursor } from './jsonContext';
import { bestEndpoints, pathOfUrl } from './templates';

const DEFS: Record<string, JsonSchema> = {
  Book: {
    type: 'object',
    required: ['id', 'title'],
    properties: {
      id: { type: 'integer', format: 'int64' },
      title: { type: 'string', description: 'As printed.' },
      genre: { $ref: '#/$defs/Genre' },
      shelf: { anyOf: [{ $ref: '#/$defs/Shelf' }, { type: 'null' }] },
      tags: { type: 'array', items: { type: 'string' } },
    },
  },
  Genre: { type: 'string', enum: ['fiction', 'poetry'] },
  Shelf: { allOf: [{ $ref: '#/$defs/Named' }, { type: 'object', properties: { size: { type: 'integer' } } }] },
  Named: { type: 'object', required: ['name'], properties: { name: { type: 'string' } } },
  Page: { type: 'object', properties: { items: { type: 'array', items: { $ref: '#/$defs/Book' } }, meta: { type: 'object' } } },
};

const page: JsonSchema = { $ref: '#/$defs/Page', $defs: DEFS };

describe('schema', () => {
  it('labels types through references, arrays, formats and nullable variants', () => {
    expect(typeLabel({ $ref: '#/$defs/Page' }, page)).toBe('Page');
    expect(typeLabel({ type: 'array', items: { $ref: '#/$defs/Book' } }, page)).toBe('array<Book>');
    expect(typeLabel({ type: 'integer', format: 'int64' }, page)).toBe('integer (int64)');
    expect(typeLabel({ anyOf: [{ $ref: '#/$defs/Shelf' }, { type: 'null' }] }, page)).toBe('Shelf | null');
  });

  it('merges allOf parts into one object shape', () => {
    const shape = objectShape({ $ref: '#/$defs/Shelf' }, page);
    expect(Object.keys(shape?.properties ?? {})).toEqual(['name', 'size']);
    expect(shape?.required).toEqual(['name']);
  });

  it('describes the key at a path with type, required flag, description and source schema', () => {
    const title = fieldAt(page, page, ['items', 0, 'title']);
    expect(title).toEqual({
      kind: 'field',
      info: { name: 'title', type: 'string', required: true, deprecated: false, description: 'As printed.', source: 'Book', enumValues: [] },
    });
    const genre = fieldAt(page, page, ['items', 3, 'genre']);
    expect(genre?.kind === 'field' && genre.info.enumValues).toEqual(['fiction', 'poetry']);
    const name = fieldAt(page, page, ['items', 0, 'shelf', 'name']);
    expect(name?.kind === 'field' && name.info.required).toBe(true);
  });

  it('marks keys a closed object does not document, and claims nothing below unknown or free-form parts', () => {
    expect(fieldAt(page, page, ['items', 0, 'isbn'])).toEqual({ kind: 'unknown', name: 'isbn', source: 'Book' });
    expect(fieldAt(page, page, ['meta', 'anything'])).toBeNull();
    expect(fieldAt(page, page, ['items', 0, 'isbn', 'x'])).toBeNull();
  });

  it('picks the response for a status: exact, then range, then default', () => {
    const responses: SpecResponse[] = ['default', '2XX', '201'].map((status) => ({ status, description: status, content: [] }));
    expect(responseFor(responses, 201)?.status).toBe('201');
    expect(responseFor(responses, 204)?.status).toBe('2XX');
    expect(responseFor(responses, 500)?.status).toBe('default');
    expect(responseFor([], 200)).toBeNull();
  });

  it('prefers a JSON media type and builds a skeleton body from required keys', () => {
    const media = jsonContent([
      { mediaType: 'text/plain', schema: null, schemaName: null, examples: [] },
      { mediaType: 'application/problem+json', schema: { $ref: '#/$defs/Book', $defs: DEFS }, schemaName: 'Book', examples: [] },
    ]);
    expect(media?.mediaType).toBe('application/problem+json');
    expect(exampleBody(media!)).toEqual({ id: 0, title: '' });
    expect(exampleBody({ ...media!, examples: [{ name: null, summary: null, value: { id: 7 } }] })).toEqual({ id: 7 });
  });
});

describe('templates', () => {
  const endpoint = (method: string, path: string): SpecEndpoint => ({ specId: 's', method, path, summary: null, operationId: null, deprecated: false });
  const endpoints = [endpoint('GET', '/loans/{id}'), endpoint('GET', '/loans/overdue'), endpoint('GET', '/files/{name}.json'), endpoint('POST', '/loans/{id}')];

  it('prefers literal segments over parameters and compares the method', () => {
    expect(bestEndpoints(endpoints, 'get', '/loans/overdue').map((e) => e.path)).toEqual(['/loans/overdue']);
    expect(bestEndpoints(endpoints, 'GET', '/loans/7').map((e) => e.path)).toEqual(['/loans/{id}']);
    expect(bestEndpoints(endpoints, 'GET', '/files/a.json').map((e) => e.path)).toEqual(['/files/{name}.json']);
    expect(bestEndpoints(endpoints, 'DELETE', '/loans/7')).toEqual([]);
  });

  it('takes the path after a host or a leading base variable', () => {
    expect(pathOfUrl('{{host}}/catalog/books?limit=2')).toBe('/catalog/books');
    expect(pathOfUrl('https://api.example/v1/x#top')).toBe('/v1/x');
    expect(pathOfUrl('localhost:8080/health')).toBe('/health');
  });
});

describe('jsonCursor', () => {
  it('finds a key position with the keys already present', () => {
    const before = '{\n  "user": "reader",\n  "pa';
    expect(jsonCursor(before)).toEqual({ path: [], position: 'key', key: null, present: ['user'], from: before.length - 3 });
  });

  it('finds a value position below nested objects and arrays', () => {
    expect(jsonCursor('{"items": [{"genre": "fi')).toMatchObject({ path: ['items', 0], position: 'value', key: 'genre' });
    expect(jsonCursor('{"items": [{}, {"a": 1}, {"genre": ')).toMatchObject({ path: ['items', 2], position: 'value', key: 'genre' });
    expect(jsonCursor('{"tags": ["a", ')).toMatchObject({ path: ['tags', 1], position: 'value', key: null });
  });

  it('is null outside the JSON', () => {
    expect(jsonCursor('')).toBeNull();
    expect(jsonCursor('{"a": 1}')).toBeNull();
  });
});

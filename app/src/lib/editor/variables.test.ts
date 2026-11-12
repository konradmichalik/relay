import { EditorState } from '@codemirror/state';
import { http } from '@relay/lang-http';
import { describe, expect, it } from 'vitest';
import { charToByte } from './blocks';
import { describeSource, variableAt } from './variables';

function state(doc: string): EditorState {
  return EditorState.create({ doc, extensions: [http()] });
}

describe('describeSource for handler names', () => {
  it('names the pre-request handler as the source', () => {
    expect(describeSource({ kind: 'preRequest', file: null, environment: null, line: null })).toBe('Set by the pre-request handler');
  });
});

describe('variableAt', () => {
  const doc = ['# Grüße 😀', 'POST {{host}}/ä/{{ path }}', 'Content-Type: application/json', '', '{"a": "{{token}}"}'].join('\n');
  const s = state(doc);

  it('finds a reference under the cursor, braces included', () => {
    const from = doc.indexOf('{{host}}');
    expect(variableAt(s, from + 3)).toEqual({ from, to: from + 8, name: 'host' });
    expect(variableAt(s, from)).toEqual({ from, to: from + 8, name: 'host' });
    expect(variableAt(s, from + 8)).toEqual({ from, to: from + 8, name: 'host' });
  });

  it('trims spaces inside the braces', () => {
    expect(variableAt(s, doc.indexOf('path'))?.name).toBe('path');
  });

  it('finds references inside a JSON body', () => {
    const from = doc.indexOf('{{token}}');
    expect(variableAt(s, from + 4)).toEqual({ from, to: from + 9, name: 'token' });
  });

  it('respects the hover side', () => {
    const from = doc.indexOf('{{host}}');
    expect(variableAt(s, from, -1)).toBeNull();
    expect(variableAt(s, from, 1)?.name).toBe('host');
  });

  it('finds nothing outside references', () => {
    expect(variableAt(s, doc.indexOf('POST') + 1)).toBeNull();
    expect(variableAt(s, doc.indexOf('Grüße'))).toBeNull();
  });

  it('gives byte offsets the core can use with non-ASCII text before it', () => {
    const from = doc.indexOf('{{host}}');
    const bytes = new TextEncoder().encode(doc.slice(0, from)).length;
    expect(charToByte(doc, from)).toBe(bytes);
    expect(new TextDecoder().decode(new TextEncoder().encode(doc).slice(bytes, bytes + 8))).toBe('{{host}}');
  });
});

describe('describeSource', () => {
  it('names kind, file, environment and line', () => {
    expect(describeSource({ kind: 'publicEnv', file: 'http-client.env.json', environment: 'local', line: 3 })).toBe(
      'Env file · http-client.env.json › local, line 3',
    );
  });

  it('leaves out what is unknown', () => {
    expect(describeSource({ kind: 'global', file: null, environment: null, line: null })).toBe('Runtime (client.global)');
    expect(describeSource({ kind: 'inline', file: 'a.http', environment: null, line: null })).toBe('In file · a.http');
  });
});

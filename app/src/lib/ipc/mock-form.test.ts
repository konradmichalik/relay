import { describe, expect, it } from 'vitest';
import { MOCK_FILES } from './mock-data';
import { mockEditRequest, mockRequestForm } from './mock-form';

const AUTH = MOCK_FILES['auth.http'];

describe('mock form', () => {
  it('reads name, URL, headers, body and handlers', () => {
    const form = mockRequestForm(AUTH, 2);
    expect(form?.name).toBe('Log in as a reader');
    expect(form?.method).toBe('POST');
    expect(form?.headers).toEqual([{ name: 'Content-Type', value: 'application/json' }]);
    expect(form?.body.kind).toBe('text');
    expect(form?.readOnly.map((part) => part.kind)).toEqual(['responseHandler']);
    expect(mockRequestForm(AUTH, 1)?.methodImplicit).toBe(false);
    expect(mockRequestForm(AUTH, 9)).toBeNull();
  });

  it('edits only the touched line', () => {
    const { text } = mockEditRequest({ path: 'auth.http', text: AUTH, index: 3, edit: { kind: 'setHeader', index: 0, name: 'Authorization', value: 'Bearer {{other}}' } });
    expect(text).toBe(AUTH.replace('Bearer {{token}}', 'Bearer {{other}}'));
    const query = mockEditRequest({ path: 'auth.http', text: AUTH, index: 1, edit: { kind: 'addQueryParam', name: 'deep', value: '1' } });
    expect(query.text).toBe(AUTH.replace('GET {{host}}/health', 'GET {{host}}/health?deep=1'));
  });

  it('adds and removes a body and refuses lines that change the structure', () => {
    const added = mockEditRequest({ path: 'auth.http', text: AUTH, index: 3, edit: { kind: 'setBody', text: '{}' } }).text;
    expect(added).toContain('Authorization: Bearer {{token}}\n\n{}\n');
    expect(mockRequestForm(added, 3)?.body).toEqual({ kind: 'text', text: '{}' });
    const removed = mockEditRequest({ path: 'auth.http', text: added, index: 3, edit: { kind: 'setBody', text: '' } }).text;
    expect(mockRequestForm(removed, 3)?.body).toEqual({ kind: 'none' });
    expect(() => mockEditRequest({ path: 'auth.http', text: AUTH, index: 3, edit: { kind: 'setBody', text: 'a\n### b' } })).toThrow();
    expect(() => mockEditRequest({ path: 'auth.http', text: AUTH, index: 3, edit: { kind: 'addHeader', name: 'Bad Name', value: '' } })).toThrow();
  });
});

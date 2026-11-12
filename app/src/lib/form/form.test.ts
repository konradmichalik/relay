// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import type { RequestOutline } from '../ipc/contract';
import type { RequestForm } from '../ipc/form-contract';
import { shortcutFor, shortcutLabel } from '../state/keys';
import { formRequest, isUndoKey, methodChoices, paramValue, undoGoesToHistory, visibleSections } from './form';

describe('form toggle shortcut', () => {
  it('is ⌥⌘F, which ⌘/ (toggle comment) and the editor keymaps leave free', () => {
    const event = { key: 'ƒ', code: 'KeyF', metaKey: true, ctrlKey: false, shiftKey: false, altKey: true };
    expect(shortcutFor(event, false)).toEqual({ kind: 'command', id: 'view.toggleForm' });
    expect(shortcutFor(event, true)).toBeNull();
    expect(shortcutLabel('view.toggleForm')).toBe('⌥⌘F');
  });
});

const form: RequestForm = {
  position: 1,
  key: '#1',
  name: null,
  method: 'GET',
  methodImplicit: false,
  url: '{{host}}/a',
  query: [],
  headers: [{ name: 'Accept', value: '*/*' }],
  body: { kind: 'none' },
  readOnly: [],
  editable: true,
};

function outline(index: number): RequestOutline {
  return { index, key: `#${index}`, name: null, method: 'GET', url: '/', line: index, span: { start: 0, end: 0 }, status: 'complete' };
}

function key(code: string, init: KeyboardEventInit = {}): KeyboardEvent {
  return new KeyboardEvent('keydown', { code, metaKey: true, ...init });
}

describe('form view logic', () => {
  it('shows only the sections a request uses or the user added', () => {
    expect(visibleSections(form, new Set())).toEqual(['headers']);
    expect(visibleSections(form, new Set(['body']))).toEqual(['headers', 'body']);
    expect(visibleSections({ ...form, headers: [], query: [{ name: 'q', value: null }] }, new Set())).toEqual(['query']);
  });

  it('edits the request under the cursor, else the first one', () => {
    const requests = [outline(1), outline(2)];
    expect(formRequest(requests, 2)).toBe(2);
    expect(formRequest(requests, null)).toBe(1);
    expect(formRequest(requests, 7)).toBe(1);
    expect(formRequest([], null)).toBeNull();
  });

  it('keeps custom methods and parameters without a value', () => {
    expect(methodChoices('GET')).not.toContain('PROPFIND');
    expect(methodChoices('PROPFIND')).toContain('PROPFIND');
    expect(paramValue('', null)).toBeNull();
    expect(paramValue('', 'x')).toBe('');
    expect(paramValue('y', null)).toBe('y');
  });

  it('sends ⌘Z to the history only when no field holds unwritten text', () => {
    const input = document.createElement('input');
    input.dataset.committed = 'a';
    input.value = 'a';
    expect(undoGoesToHistory(input)).toBe(true);
    input.value = 'ab';
    expect(undoGoesToHistory(input)).toBe(false);
    expect(undoGoesToHistory(document.createElement('button'))).toBe(true);
    expect(undoGoesToHistory(document.createElement('textarea'))).toBe(false);
    expect(isUndoKey(key('KeyZ'))).toBe('undo');
    expect(isUndoKey(key('KeyZ', { shiftKey: true }))).toBe('redo');
    expect(isUndoKey(key('KeyY'))).toBeNull();
    expect(isUndoKey(key('KeyZ', { metaKey: false }))).toBeNull();
  });
});

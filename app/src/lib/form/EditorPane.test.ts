// @vitest-environment jsdom
import { EditorView } from '@codemirror/view';
import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { dispatch } from '../commands';
import type { FileOutline } from '../ipc/contract';
import type { RequestEdit } from '../ipc/form-contract';
import { mockEditRequest, mockRequestForm } from '../ipc/mock-form';
import EditorPane from './EditorPane.svelte';

Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

const text = '### Login\nPOST {{host}}/login\nContent-Type: application/json\n\n{"user": "reader"}\n\n> {% client.global.set("token", response.body.token); %}\n';

const outline: FileOutline = {
  path: '/a.http',
  dialect: 'jetBrains',
  requestCount: 1,
  diagnosticCount: 0,
  requests: [{ index: 1, key: 'Login', name: 'Login', method: 'POST', url: '/login', line: 2, span: { start: 0, end: text.length }, status: 'complete' }],
  diagnostics: [],
};

function setup(props: { view?: 'text' | 'form'; readOnly?: boolean; gate?: Promise<void>; refuse?: RequestEdit['kind'] } = {}) {
  const onView = vi.fn();
  const onChange = vi.fn();
  const onSend = vi.fn();
  const edits: RequestEdit[] = [];
  const result = render(EditorPane, {
    path: '/a.http',
    text,
    outline,
    readOnly: props.readOnly ?? false,
    onChange,
    onSend,
    view: props.view ?? 'form',
    onView,
    activeRequest: 1,
    loadForm: async (current: string, index: number) => mockRequestForm(current, index),
    editRequest: async (current: string, index: number, edit: RequestEdit) => {
      edits.push(edit);
      await props.gate;
      if (edit.kind === props.refuse) throw new Error('edit.invalid_url');
      return mockEditRequest({ path: '/a.http', text: current, index, edit }).text;
    },
  });
  return { ...result, onView, onChange, onSend, edits };
}

describe('EditorPane', () => {
  it('shows only the sections the request uses, read-only parts and the add affordance', async () => {
    const { findByRole, getByRole, queryByRole, container } = setup();
    await findByRole('form', { name: 'Request form' });
    expect(getByRole('heading', { name: 'Headers' })).toBeTruthy();
    expect(getByRole('heading', { name: 'Body' })).toBeTruthy();
    expect(queryByRole('heading', { name: 'Query parameters' })).toBeNull();
    expect(getByRole('heading', { name: 'Response handler' })).toBeTruthy();
    expect(getByRole('group', { name: 'Add to the request' }).textContent).toContain('Query parameter');
    expect((getByRole('textbox', { name: 'URL' }) as HTMLInputElement).value).toBe('{{host}}/login');
    expect(container.querySelector('.text')?.classList.contains('hidden')).toBe(true);
  });

  it('writes a field through the edit API into the editor text', async () => {
    const { findByRole, onChange, edits } = setup();
    const value = (await findByRole('textbox', { name: /Header value/ })) as HTMLInputElement;
    value.value = 'text/plain';
    await fireEvent.change(value);
    await waitFor(() => expect(onChange).toHaveBeenCalledWith(text.replace('application/json', 'text/plain')));
    expect(edits).toEqual([{ kind: 'setHeader', index: 0, name: 'Content-Type', value: 'text/plain' }]);
  });

  it('writes edits made while another is in flight one after the other, each against the latest text', async () => {
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    const { findByRole, onChange } = setup({ gate });
    const url = (await findByRole('textbox', { name: 'URL' })) as HTMLInputElement;
    url.value = '{{host}}/sign-in';
    await fireEvent.change(url);
    const value = (await findByRole('textbox', { name: /Header value/ })) as HTMLInputElement;
    value.value = 'text/plain';
    await fireEvent.change(value);
    release();
    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(2));
    expect(onChange).toHaveBeenLastCalledWith(text.replace('/login', '/sign-in').replace('application/json', 'text/plain'));
  });

  it('asks again when the text was typed in while an edit was in flight', async () => {
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    const { findByRole, onChange, edits, container } = setup({ gate });
    const url = (await findByRole('textbox', { name: 'URL' })) as HTMLInputElement;
    url.value = '{{host}}/sign-in';
    await fireEvent.change(url);
    const view = EditorView.findFromDOM(container.querySelector('.cm-editor') as HTMLElement)!;
    view.dispatch({ changes: { from: view.state.doc.length, insert: '# typed\n' } });
    release();
    await waitFor(() => expect(edits).toHaveLength(2));
    await waitFor(() => expect(onChange).toHaveBeenLastCalledWith(`${text.replace('/login', '/sign-in')}# typed\n`));
  });

  it('links a refused edit to the field that caused it', async () => {
    const { findByRole, getByRole } = setup({ refuse: 'setUrl' });
    const url = (await findByRole('textbox', { name: 'URL' })) as HTMLInputElement;
    url.value = 'not a url';
    await fireEvent.change(url);
    const alert = await findByRole('alert');
    expect(url.getAttribute('aria-invalid')).toBe('true');
    expect(url.getAttribute('aria-describedby')).toBe(alert.id);
    expect(getByRole('textbox', { name: 'Name' }).getAttribute('aria-invalid')).not.toBe('true');
  });

  it('undoes a form edit with ⌘Z when no field holds unwritten text', async () => {
    const { findByRole, onChange, container } = setup();
    const url = (await findByRole('textbox', { name: 'URL' })) as HTMLInputElement;
    url.value = '{{host}}/sign-in';
    await fireEvent.change(url);
    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
    const form = container.querySelector('.form') as HTMLElement;
    await fireEvent.keyDown(form, { code: 'KeyZ', metaKey: true });
    expect(onChange).toHaveBeenLastCalledWith(text);
  });

  it('sends the request of the form with the Send button next to the URL', async () => {
    const { findByRole, onSend } = setup();
    // The text editor stays mounted behind the form and has its own chip: the button must be the form's.
    const form = (await findByRole('button', { name: 'Edit in text' })).closest('.form');
    const button = [...document.querySelectorAll('button')].find((candidate) => form?.contains(candidate) && candidate.getAttribute('aria-label') === 'Send this request (⌘↵)');
    expect(button).toBeTruthy();
    if (!button) return;
    expect(button.textContent).toContain('Send');
    expect(button.querySelector('svg')).not.toBeNull();
    await fireEvent.click(button);
    expect(onSend).toHaveBeenCalledWith(1);
  });

  it('sends with ⌘↵ from a field of the form, where the text editor is hidden', async () => {
    const { findByLabelText, onSend } = setup();
    const url = await findByLabelText('URL');
    await fireEvent.keyDown(url, { key: 'Enter', metaKey: true });
    expect(onSend).toHaveBeenCalledWith(1);
  });

  it('leaves the focused field before ⌘↵ sends, so a textarea writes its value, and takes the focus back', async () => {
    const { findByRole, onSend } = setup();
    const body = (await findByRole('textbox', { name: 'Body' })) as HTMLTextAreaElement;
    // jsdom fires no `change` on blur; the browser does, which is what writes the value.
    const events: string[] = [];
    body.addEventListener('blur', () => events.push('blur'));
    onSend.mockImplementation(() => events.push('send'));
    body.focus();
    await fireEvent.keyDown(body, { key: 'Enter', metaKey: true });
    await waitFor(() => expect(onSend).toHaveBeenCalledWith(1));
    expect(events).toEqual(['blur', 'send']);
    expect(document.activeElement).toBe(body);
  });

  it('switches with ⌥⌘F, and opens read-only parts in the text', async () => {
    const { onView } = setup({ view: 'text' });
    dispatch('view.toggleForm');
    expect(onView).toHaveBeenLastCalledWith('form');

    const form = setup();
    await fireEvent.click(await form.findByRole('button', { name: 'Edit in text' }));
    expect(form.onView).toHaveBeenLastCalledWith('text');
  });

  it('keeps read-only files in the text view', async () => {
    const { queryByRole, onView } = setup({ view: 'form', readOnly: true });
    dispatch('view.toggleForm');
    expect(onView).not.toHaveBeenCalled();
    expect(queryByRole('form')).toBeNull();
  });
});

// @vitest-environment jsdom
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

function setup(props: { view?: 'text' | 'form'; readOnly?: boolean } = {}) {
  const onView = vi.fn();
  const onChange = vi.fn();
  const edits: RequestEdit[] = [];
  const result = render(EditorPane, {
    path: '/a.http',
    text,
    outline,
    readOnly: props.readOnly ?? false,
    onChange,
    onSend: vi.fn(),
    view: props.view ?? 'form',
    onView,
    activeRequest: 1,
    loadForm: async (current: string, index: number) => mockRequestForm(current, index),
    editRequest: async (current: string, index: number, edit: RequestEdit) => {
      edits.push(edit);
      return mockEditRequest({ path: '/a.http', text: current, index, edit }).text;
    },
  });
  return { ...result, onView, onChange, edits };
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
    const value = (await findByRole('textbox', { name: 'Header value' })) as HTMLInputElement;
    value.value = 'text/plain';
    await fireEvent.change(value);
    await waitFor(() => expect(onChange).toHaveBeenCalledWith(text.replace('application/json', 'text/plain')));
    expect(edits).toEqual([{ kind: 'setHeader', index: 0, name: 'Content-Type', value: 'text/plain' }]);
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

  it('switches with the toggle and ⌥⌘F, and opens read-only parts in the text', async () => {
    const { getByRole, onView } = setup({ view: 'text' });
    await fireEvent.click(getByRole('button', { name: 'Form' }));
    expect(onView).toHaveBeenLastCalledWith('form');
    dispatch('view.toggleForm');
    expect(onView).toHaveBeenLastCalledWith('form');

    const form = setup();
    await fireEvent.click(await form.findByRole('button', { name: 'Edit in text' }));
    expect(form.onView).toHaveBeenLastCalledWith('text');
  });

  it('keeps read-only files in the text view', async () => {
    const { getByRole, queryByRole, onView } = setup({ view: 'form', readOnly: true });
    const toggle = getByRole('button', { name: /Form/ });
    expect(toggle.getAttribute('aria-disabled')).toBe('true');
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(toggle);
    expect(onView).not.toHaveBeenCalled();
    expect(queryByRole('form')).toBeNull();
  });
});

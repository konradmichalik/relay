// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';

// Matches a <pre> by its exact text; the default matcher collapses the whitespace that matters here.
const pre = (test: (text: string) => boolean) => (_: string, element: Element | null) =>
  element?.tagName === 'PRE' && test(element.textContent ?? '');
import { tick } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import type { Check, History, HistoryEntry, ReceivedResponse, Redirect, RequestResult, TransportPhase } from '../ipc/contract';
import type { ResponseState } from '../views';
import ResponsePanel from './ResponsePanel.svelte';

const dataUrl = (text: string, type = 'text/plain'): string => `data:${type};base64,${btoa(text)}`;

function done(options: {
  status?: number | null;
  contentType?: string;
  body?: string;
  checks?: Check[];
  error?: RequestResult['error'];
  globalsSet?: string[];
  url?: string;
  redirects?: Redirect[];
}): ResponseState {
  const { status = 200, contentType = 'application/json', body = '{"ok":true}', checks = [], error = null } = options;
  const url = options.url ?? 'https://pulse.ddev.site/api/login';
  const response: ReceivedResponse | null =
    status === null
      ? null
      : {
          status,
          durationMs: 184,
          sizeBytes: body.length,
          timings: { dnsMs: 11, connectMs: 18, tlsMs: 29, firstByteMs: 107, downloadMs: 19, totalMs: 184 },
          headers: [['Content-Type', contentType]],
          redirects: options.redirects ?? [],
        };
  return {
    kind: 'done',
    method: 'POST',
    url,
    response,
    bodyUrl: status === null ? null : dataUrl(body, contentType),
    bodySource: status === null ? null : { runId: 'run-1', requestId: 'auth.http#Login' },
    result: {
      id: 'auth.http#Login',
      file: 'auth.http',
      line: 3,
      name: 'Login',
      request: { method: 'POST', url },
      response: response && { status: response.status, durationMs: 184, sizeBytes: body.length },
      checks,
      globalsSet: options.globalsSet ?? [],
      warnings: [],
      error,
    },
  };
}

function entry(index: number): HistoryEntry {
  return {
    id: `e${index}`,
    timestampMs: Date.UTC(2026, 10, 11, 9, index),
    environment: 'staging',
    method: 'POST',
    url: 'https://pulse.ddev.site/api/login',
    status: index === 2 ? 500 : 200,
    durationMs: 100 + index,
    sizeBytes: 12,
    headers: [['Content-Type', 'text/plain']],
    bodyTruncated: false,
    checks: [],
    error: null,
    redirects: [],
  };
}

const history: History = { key: 'auth.http#Login', entries: [entry(1), entry(2), entry(3)] };

function renderPanel(state: ResponseState, extra: { history?: History | null; position?: number | null } = {}) {
  const onNavigate = vi.fn();
  const onCancel = vi.fn();
  const onSaveBody = vi.fn();
  const result = render(ResponsePanel, {
    state,
    history: extra.history ?? null,
    position: extra.position ?? null,
    onNavigate,
    onCancel,
    historyBodyUrl: (id: string) => dataUrl(`body of ${id}`),
    onSaveBody,
  });
  return { ...result, onNavigate, onCancel, onSaveBody };
}

const passed: Check = { name: 'Status is 200', status: 'passed', message: null, line: 5 };
const failed: Check = { name: 'Token present', status: 'failed', message: 'response.body.token is undefined', line: 6 };

describe('ResponsePanel', () => {
  it('shows the empty state when idle', () => {
    renderPanel({ kind: 'idle' });
    expect(screen.getByText('No response yet')).toBeTruthy();
  });

  it('shows the status code as a figure tile with the reason beside it', () => {
    renderPanel(done({ status: 404 }));
    expect(screen.getByText('404', { selector: '.figure' })).toBeTruthy();
    expect(screen.getByText('Not Found', { selector: '.reason' })).toBeTruthy();
  });

  it('sums the checks up as a pill in the result row, hidden from assistive tech because the checks line says it', () => {
    renderPanel(done({ checks: [passed] }));
    const ok = document.querySelector('.pill');
    expect(ok?.textContent).toContain('1/1 checks');
    expect(ok?.classList.contains('ok')).toBe(true);
    expect(ok?.getAttribute('aria-hidden')).toBe('true');
  });

  it('turns the pill red when a check failed and omits it without checks', () => {
    const { unmount } = renderPanel(done({ checks: [passed, failed] }));
    const pill = document.querySelector('.pill');
    expect(pill?.textContent).toContain('1/2 checks');
    expect(pill?.classList.contains('risk')).toBe(true);
    unmount();
    renderPanel(done({ checks: [] }));
    expect(document.querySelector('.pill')).toBeNull();
  });

  it('marks time and size with an icon in front of the value, names them for assistive tech and draws the phases as a small chart', () => {
    renderPanel(done({}));
    const leads = [...document.querySelectorAll('.measure .line > .lead')];
    expect(leads).toHaveLength(2);
    for (const lead of leads) expect(lead.querySelector('svg')).not.toBeNull();
    // The names stay in the page for screen readers, but no longer take a row of their own.
    expect(screen.getByText('Time', { selector: '.caption' }).closest('.line')).not.toBeNull();
    expect(screen.getByText('Size', { selector: '.caption' }).closest('.line')).not.toBeNull();
    expect(document.querySelectorAll('.spark span').length).toBe(5);
  });

  it('shows the number of headers on the Header tab without changing the tab name', () => {
    renderPanel(done({}));
    const tab = screen.getByRole('tab', { name: 'Header' });
    expect(tab.querySelector('.count')?.textContent).toBe('1');
    expect(tab.querySelector('.count')?.getAttribute('aria-hidden')).toBe('true');
  });

  it('searches the body from a field in the tab bar, counts the hits and steps through them', async () => {
    renderPanel(done({ body: '{"token":"abc","tokenType":"x","n":1}' }));
    await screen.findByText('"token"');
    const field = screen.getByRole('searchbox', { name: 'Search in the response' });
    await fireEvent.input(field, { target: { value: 'token' } });
    expect(document.querySelector('.search .count')?.textContent).toBe('1 of 2');
    expect(document.querySelectorAll('.rl-hit')).toHaveLength(2);
    expect(document.querySelectorAll('.rl-hit-current')).toHaveLength(1);
    await fireEvent.keyDown(field, { key: 'Enter' });
    expect(document.querySelector('.search .count')?.textContent).toBe('2 of 2');
    await fireEvent.keyDown(field, { key: 'Enter', shiftKey: true });
    expect(document.querySelector('.search .count')?.textContent).toBe('1 of 2');
    await fireEvent.input(field, { target: { value: 'zzz' } });
    expect(document.querySelector('.search .count')?.textContent).toBe('No hits');
    await fireEvent.keyDown(field, { key: 'Escape' });
    expect((field as HTMLInputElement).value).toBe('');
    expect(document.querySelectorAll('.rl-hit')).toHaveLength(0);
  });

  it('renders a JSON response pretty-printed with the JSON view selected', async () => {
    renderPanel(done({ body: '{"token":"abc","n":1}' }));
    expect(screen.getByText('200', { selector: '.figure' })).toBeTruthy();
    expect(await screen.findByText('"token"')).toBeTruthy();
    const switcher = screen.getByRole('combobox') as HTMLSelectElement;
    expect(switcher.value).toBe('json');
    await fireEvent.change(switcher, { target: { value: 'hex' } });
    expect(await screen.findByText(pre((text) => text.startsWith('00000000  7b 22')))).toBeTruthy();
  });

  it('shows HTML as source first and previews it in a sandboxed frame', async () => {
    const { container } = renderPanel(done({ contentType: 'text/html', body: '<p>Hi</p>' }));
    expect(await screen.findByText('<p>Hi</p>')).toBeTruthy();
    await fireEvent.change(screen.getByRole('combobox'), { target: { value: 'preview' } });
    const frame = container.querySelector('iframe');
    expect(frame?.getAttribute('sandbox')).toBe('');
    expect(frame?.getAttribute('title')).toBeTruthy();
    expect(frame?.getAttribute('srcdoc')).toContain("default-src 'none'");
  });

  it('previews images and offers hex', async () => {
    renderPanel(done({ contentType: 'image/png', body: '\x89PNG\r\n' }));
    const image = (await screen.findByRole('img')) as HTMLImageElement;
    expect(image.src.startsWith('data:image/png;base64,')).toBe(true);
    expect(screen.getByRole('option', { name: 'Hex' })).toBeTruthy();
  });

  it('switches between Body, Header and Raw tabs with arrow keys', async () => {
    renderPanel(done({ contentType: 'text/plain', body: 'hello' }));
    const body = screen.getByRole('tab', { name: 'Body' });
    await fireEvent.keyDown(body, { key: 'ArrowRight' });
    expect(screen.getByRole('tab', { name: 'Header' }).getAttribute('aria-selected')).toBe('true');
    expect(screen.getByRole('rowheader', { name: 'Content-Type' })).toBeTruthy();
    await fireEvent.keyDown(screen.getByRole('tab', { name: 'Header' }), { key: 'ArrowRight' });
    expect(await screen.findByText(pre((text) => text === 'HTTP/1.1 200 OK\nContent-Type: text/plain\n\nhello'))).toBeTruthy();
  });

  it('says "No body" for an empty body', async () => {
    renderPanel(done({ status: 204, body: '' }));
    expect(await screen.findByText('No body')).toBeTruthy();
  });

  it('collapses passing checks and expands failures', async () => {
    const { unmount } = renderPanel(done({ checks: [passed, passed], globalsSet: ['token'] }));
    const summary = screen.getByRole('button', { name: /2 checks passed/ });
    expect(summary.getAttribute('aria-expanded')).toBe('false');
    expect(summary.textContent).not.toContain('sets token');
    expect(document.querySelector('.footer .chip')?.textContent).toBe('token → global');
    await fireEvent.click(summary);
    expect(summary.getAttribute('aria-expanded')).toBe('true');
    unmount();

    renderPanel(done({ status: 401, checks: [failed, passed] }));
    const failing = screen.getByRole('button', { name: /1 of 2 checks failed/ });
    expect(failing.getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText('response.body.token is undefined')).toBeTruthy();
  });

  it('expands phase timings on a click on the duration', async () => {
    renderPanel(done({}));
    const duration = screen.getByRole('button', { name: 'Time 184 ms' });
    await fireEvent.click(duration);
    expect(screen.getByText('Wait 107 ms')).toBeTruthy();
  });

  it.each([
    ['transport.refused', 'No connection', /pulse\.ddev\.site refused the connection/],
    ['transport.dns', 'Host not found', /could not be resolved/],
    ['transport.timeout', 'Timeout', /did not answer in time/],
    ['transport.tls_untrusted', 'Certificate not trusted', /macOS keychain/],
    ['transport.too_many_redirects', 'Too many redirects', /@no-redirect/],
    ['transport.io', 'Connection failed', /No response arrived/],
    ['resolve.missing_file', 'Not sent', /No response arrived/],
  ])('renders transport error %s', (kind, title, hint) => {
    renderPanel(done({ status: null, error: { kind, message: `${kind} detail` } }));
    expect(screen.getByText(title)).toBeTruthy();
    expect(screen.getByText(hint)).toBeTruthy();
    expect(screen.getByText(`${kind} detail`)).toBeTruthy();
    expect(screen.queryByRole('tablist')).toBeNull();
  });

  it('keeps the response visible on a script error', async () => {
    renderPanel(done({ error: { kind: 'script.exception', message: 'TypeError at auth.http:15:42' } }));
    expect(screen.getByText('200', { selector: '.figure' })).toBeTruthy();
    expect(screen.getByText('Handler aborted')).toBeTruthy();
    expect(screen.getByText(/No variables were set/)).toBeTruthy();
    expect(screen.getByRole('tablist')).toBeTruthy();
  });

  it('shows sending with a cancel action', async () => {
    const { onCancel } = renderPanel({ kind: 'sending', method: 'GET', url: 'https://a.test/', startedAt: Date.now(), phase: null });
    expect(screen.getByText('Waiting for response')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it('lists missing variables of a refused start', () => {
    renderPanel({
      kind: 'refused',
      error: { kind: 'resolve.missing_variable', message: 'password is not defined', missingVariables: ['password', 'user'] },
    });
    expect(screen.getByText('Not sent')).toBeTruthy();
    expect(screen.getByText('password')).toBeTruthy();
    expect(screen.getByText('user')).toBeTruthy();
  });

  it('shows ‹ n / m › and navigates with [ and ]', async () => {
    const { onNavigate } = renderPanel(done({}), { history });
    expect(screen.getByText('3 / 3')).toBeTruthy();
    await fireEvent.keyDown(window, { key: '[' });
    expect(onNavigate).toHaveBeenLastCalledWith(2);
    await fireEvent.keyDown(window, { key: ']' });
    expect(onNavigate).toHaveBeenCalledTimes(1);
  });

  it('ignores [ while typing in an input or the editor', async () => {
    const { onNavigate } = renderPanel(done({}), { history });
    const editor = document.createElement('div');
    editor.setAttribute('contenteditable', 'true');
    document.body.append(editor);
    await fireEvent.keyDown(editor, { key: '[' });
    expect(onNavigate).not.toHaveBeenCalled();
    editor.remove();
  });

  it('shows a history entry as a past response with a way back', async () => {
    const { onNavigate } = renderPanel(done({}), { history, position: 2 });
    expect(screen.getByText('2 / 3')).toBeTruthy();
    expect(screen.getByText('500', { selector: '.figure' })).toBeTruthy();
    expect(screen.getByText('Internal Server Error', { selector: '.reason' })).toBeTruthy();
    expect(screen.getByText(/Past response from/).textContent).toContain('staging');
    expect(await screen.findByText('body of e2')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Back to latest' }));
    expect(onNavigate).toHaveBeenLastCalledWith(null);
    await fireEvent.click(screen.getByRole('button', { name: 'Newer response (])' }));
    expect(onNavigate).toHaveBeenLastCalledWith(null);
    await fireEvent.click(screen.getByRole('button', { name: 'Older response ([)' }));
    expect(onNavigate).toHaveBeenLastCalledWith(1);
  });

  it('announces the history entry it steps to', () => {
    renderPanel(done({}), { history, position: 2 });
    expect(document.querySelector('[aria-live]')?.textContent).toBe('Response 2 of 3: 500 Internal Server Error');
  });

  it('keeps the focus in the panel when a step replaces the focused control', async () => {
    const { rerender, onNavigate } = renderPanel(done({}), { history });
    onNavigate.mockImplementation((position: number | null) => void rerender({ position }));
    screen.getByRole('button', { name: 'Time 184 ms' }).focus();
    await fireEvent.keyDown(window, { key: '[' });
    await tick();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Older response ([)' }));
  });

  it('fetches the body once when the history arrives after the response', async () => {
    const fetches = vi.spyOn(globalThis, 'fetch');
    const state = done({ body: '{"token":"abc"}' });
    const { rerender } = renderPanel(state);
    expect(await screen.findByText('"token"')).toBeTruthy();

    await rerender({ state, history: { key: 'auth.http#Login', entries: [entry(1)] } });
    await screen.findByText('"token"');

    expect(fetches).toHaveBeenCalledTimes(1);
    fetches.mockRestore();
  });
});

describe('ResponsePanel states (concept §6.7)', () => {
  const sending = (phase: TransportPhase | null): ResponseState => ({
    kind: 'sending',
    method: 'GET',
    url: 'https://a.test/',
    startedAt: Date.now(),
    phase,
  });

  it.each([
    ['dns', 'Resolving host'],
    ['connect', 'Connecting'],
    ['tls', 'TLS handshake'],
    ['first_byte', 'Waiting for first byte'],
    ['download', 'Downloading'],
  ] as const)('shows the sending phase %s', (phase, label) => {
    renderPanel(sending(phase));
    expect(screen.getByText(label)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Cancel' })).toBeTruthy();
  });

  it('announces sending once and keeps the elapsed time out of the live region', () => {
    const { container } = renderPanel(sending('connect'));
    const live = [...container.querySelectorAll('[aria-live]')];
    expect(live).toHaveLength(1);
    expect(live[0].textContent).toBe('Sending request');
  });

  it('announces the result in the same live region', async () => {
    const { container, rerender } = renderPanel(sending('first_byte'));
    const live = container.querySelector('[aria-live]');
    await rerender({ state: done({ status: 404 }) });
    expect(container.querySelector('[aria-live]')).toBe(live);
    expect(live?.textContent).toBe('Response: 404 Not Found');
  });

  it.each([
    ['dns', 'Timed out resolving the host'],
    ['connect', 'Timed out while connecting'],
    ['tls', 'Timed out in the TLS handshake'],
    ['first_byte', 'Timed out waiting for the first byte'],
    ['download', 'Timed out while downloading'],
  ] as const)('names the phase %s that timed out', (phase, title) => {
    renderPanel(done({ status: null, error: { kind: 'transport.timeout', message: 'timed out', phase } }));
    expect(screen.getByText(title)).toBeTruthy();
    expect(screen.getByText(/did not answer in time/)).toBeTruthy();
  });

  it('adds a schema deviation or an undocumented status to the announcement', async () => {
    const base = done({ status: 200 });
    if (base.kind !== 'done') throw new Error('unreachable');
    const schema = { status: 'deviates' as const, matchedOperation: null, response: '200', schemaName: 'Book', mediaType: 'application/json', deviations: [], moreDeviations: 2, note: null };
    const { container, rerender } = renderPanel({ ...base, result: { ...base.result, schema } });
    const live = container.querySelector('[aria-live]');
    expect(live?.textContent).toBe('Response: 200 OK, 2 schema deviations');
    await rerender({ state: { ...base, result: { ...base.result, schema: { ...schema, status: 'undocumentedStatus', moreDeviations: 0 } } } });
    expect(live?.textContent).toBe('Response: 200 OK, Status 200 is not documented in the spec');
    await rerender({ state: { ...base, result: { ...base.result, schema: { ...schema, status: 'matches', moreDeviations: 0 } } } });
    expect(live?.textContent).toBe('Response: 200 OK');
  });

  it('heads the panel with a level 2 heading, so the docs and diff headings below it nest', () => {
    renderPanel({ kind: 'idle' });
    expect(screen.getByRole('heading', { level: 2, name: 'Response' })).toBeTruthy();
  });

  it('gives a plain TLS failure its own hint', () => {
    renderPanel(done({ status: null, error: { kind: 'transport.tls', message: 'handshake failure' } }));
    expect(screen.getByText('TLS failed')).toBeTruthy();
    expect(screen.getByText(/TLS handshake with pulse\.ddev\.site failed/)).toBeTruthy();
  });

  it.each([
    ['transport.refused', 'http://localhost:8080/', /DDEV or OrbStack/],
    ['transport.refused', 'https://api.example.com/', /Check the host and port/],
    ['transport.dns', 'https://shop.test/', /DDEV or OrbStack/],
    ['transport.dns', 'https://api.example.com/', /Check the host name and the network/],
  ])('hints %s for %s', (kind, url, hint) => {
    renderPanel(done({ status: null, url, error: { kind, message: 'detail' } }));
    expect(screen.getByText(hint)).toBeTruthy();
    if (!url.includes('localhost') && !url.includes('.test')) {
      expect(screen.queryByText(/DDEV/)).toBeNull();
    }
  });

  it('shows the redirect chain of a live response', () => {
    renderPanel(
      done({
        redirects: [
          { status: 301, url: 'http://pulse.ddev.site/login', location: 'https://pulse.ddev.site/login' },
          { status: 302, url: 'https://pulse.ddev.site/login', location: 'https://pulse.ddev.site/account' },
        ],
      }),
    );
    const chain = screen.getByRole('list', { name: 'Followed 2 redirects' });
    const hops = [...chain.querySelectorAll('li')].map((item) => item.textContent?.replace(/\s+/g, ' ').trim());
    expect(hops).toEqual(['301 http://pulse.ddev.site/login', '302 https://pulse.ddev.site/login', '200 https://pulse.ddev.site/account']);
  });

  it('shows the redirect chain of a history entry', () => {
    const redirected = { ...entry(2), redirects: [{ status: 308, url: 'https://old.example/api/login', location: 'https://new.example/api/login' }] };
    renderPanel(done({}), { history: { key: 'auth.http#Login', entries: [entry(1), redirected, entry(3)] }, position: 2 });
    const chain = screen.getByRole('list', { name: 'Followed 1 redirect' });
    expect(chain.textContent).toContain('https://old.example/api/login');
    expect(chain.textContent).toContain('https://new.example/api/login');
  });

  it('shows no chain without redirects', () => {
    renderPanel(done({}));
    expect(screen.queryByRole('list')).toBeNull();
  });

  it('saves a live body under the last path segment', async () => {
    const { onSaveBody } = renderPanel(done({}));
    await fireEvent.click(await screen.findByRole('button', { name: 'Save body …' }));
    expect(onSaveBody).toHaveBeenCalledWith({ runId: 'run-1', requestId: 'auth.http#Login' }, 'login.json');
  });

  it('shows the save action as an icon with a short label and keeps the full name for assistive tech and the tooltip', async () => {
    renderPanel(done({}));
    const button = await screen.findByRole('button', { name: 'Save body …' });
    expect(button.textContent?.trim()).toBe('Save');
    button.dispatchEvent(new Event('focus'));
    expect(document.querySelector('[role="tooltip"]')?.textContent).toBe('Save body …');
    button.dispatchEvent(new Event('blur'));
    expect(button.querySelector('svg[aria-hidden="true"]')).not.toBeNull();
  });

  it('saves an image under its file name', async () => {
    const { onSaveBody } = renderPanel(done({ contentType: 'image/png', body: '\x89PNG\r\n', url: 'https://a.test/img/cover.png' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Save body …' }));
    expect(onSaveBody).toHaveBeenCalledWith({ runId: 'run-1', requestId: 'auth.http#Login' }, 'cover.png');
  });

  it('saves a history body from the history store', async () => {
    const { onSaveBody } = renderPanel(done({}), { history, position: 2 });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save body …' }));
    expect(onSaveBody).toHaveBeenCalledWith({ historyKey: 'auth.http#Login', entryId: 'e2' }, 'login.txt');
  });

  it('offers no save without a body source', async () => {
    renderPanel({ ...done({ body: 'kept' }), bodySource: null } as ResponseState);
    expect(await screen.findByText('kept')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Save body …' })).toBeNull();
  });

  it('shows where a handler file failed', () => {
    renderPanel(
      done({ error: { kind: 'script.exception', message: 'TypeError: x is undefined', location: { file: 'handlers/login.js', line: 12 } } }),
    );
    expect(screen.getByText('handlers/login.js:12')).toBeTruthy();
    expect(screen.getByText('Handler aborted')).toBeTruthy();
  });
});

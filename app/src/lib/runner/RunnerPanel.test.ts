// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { PlannedRequest, RequestResult, RunSummary } from '../ipc/contract';
import { applyEvent, refusedView, startView, type RunView } from '../state/runner';
import type { RunnerPanelProps } from '../views';
import RunnerPanel from './RunnerPanel.svelte';

const planned = (id: string, name: string | null, file = 'catalog.http'): PlannedRequest => ({ id, file, line: id.length, name, method: 'GET' });
const result = (p: PlannedRequest, patch: Partial<RequestResult> = {}): RequestResult => ({
  ...p,
  request: { method: 'GET', url: 'http://127.0.0.1:8787/catalog/books' },
  response: { status: 200, durationMs: 42, sizeBytes: 10 },
  checks: [{ name: `${p.name} works`, status: 'passed', message: null, line: null }],
  globalsSet: [],
  warnings: [],
  error: null,
  ...patch,
});
const summary = (exitCode: number): RunSummary => ({
  schemaVersion: 1,
  tool: { name: 'relay', version: 'test' },
  run: { startedAt: '', durationMs: 180, environment: 'local', workspace: '/w', status: 'failed', exitCode, counts: { requests: 3, passed: 1, failed: 1, skipped: 0, errors: 1 } },
  results: [],
});

const LIST = planned('catalog.http#List', 'List books');
const MISSING = planned('catalog.http#Missing', 'Missing book');
const MIRROR = planned('shelves/shelves.http#Mirror', 'Unreachable mirror', 'shelves/shelves.http');
const START = startView({ paths: ['/w/catalog.http'], environment: 'local', requests: null, bail: false, startedAt: 0 });

function running(): RunView {
  const view = applyEvent(START, { type: 'runStarted', requests: [LIST, MISSING, MIRROR] }, 1);
  return { ...applyEvent(view, { type: 'requestStarted', request: LIST }, 2), runId: 'run-1' };
}

function finished(exitCode = 2): RunView {
  let view = running();
  view = applyEvent(view, { type: 'requestFinished', result: result(LIST) }, 3);
  const failedCheck = { name: 'Book exists', status: 'failed' as const, message: 'expected 200, got 404', line: 7 };
  view = applyEvent(view, { type: 'requestFinished', result: result(MISSING, { response: { status: 404, durationMs: 30, sizeBytes: 1 }, checks: [failedCheck] }) }, 4);
  view = applyEvent(view, { type: 'requestFinished', result: result(MIRROR, { response: null, checks: [], error: { kind: 'transport.refused', message: 'connection refused: localhost:9' } }) }, 5);
  return { ...applyEvent(view, { type: 'runFinished', summary: summary(exitCode) }, 6), command: 'relay run catalog.http --env local' };
}

function renderPanel(run: RunView, overrides: Partial<RunnerPanelProps> = {}) {
  const props: RunnerPanelProps = {
    run,
    bail: false,
    onBail: vi.fn(),
    failuresOnly: false,
    onFailuresOnly: vi.fn(),
    requestFor: () => null,
    onBack: vi.fn(),
    onCancel: vi.fn(),
    onRerunFailed: vi.fn(),
    onRunAgain: vi.fn(),
    onExportJunit: vi.fn(),
    onOpenRow: vi.fn(),
    copy: vi.fn(async () => {}),
    ...overrides,
  };
  render(RunnerPanel, props);
  return props;
}

const statusLive = (): string => document.querySelector('[aria-live="polite"]')?.textContent ?? '';
const countsText = (): string => document.querySelector('.counts')?.textContent?.replace(/\s+/g, ' ').trim() ?? '';

/** What a keyboard user sees: the tooltip after the element took focus. */
function tooltipOf(element: Element): string | undefined {
  element.dispatchEvent(new Event('focus'));
  const text = document.querySelector('[role="tooltip"]')?.textContent ?? undefined;
  element.dispatchEvent(new Event('blur'));
  return text;
}

describe('RunnerPanel check pills', () => {
  it('shows passed over total checks on every row that has checks, green or red, and none without', () => {
    renderPanel(finished());
    const pills = [...document.querySelectorAll('li[data-status] > .row')].map((row) => ({
      name: row.querySelector('.name')?.firstChild?.textContent,
      pill: row.querySelector('.pill')?.textContent?.trim() ?? null,
      tone: row.querySelector('.pill')?.className.split(' ').find((name) => name === 'ok' || name === 'risk') ?? null,
    }));
    expect(pills).toEqual([
      { name: 'List books', pill: '1/1', tone: 'ok' },
      { name: 'Missing book', pill: '0/1', tone: 'risk' },
      { name: 'Unreachable mirror', pill: null, tone: null },
    ]);
  });

  it('keeps the pill neutral without a check icon when checks were skipped, and shows two-digit counts in full', () => {
    const checks = Array.from({ length: 12 }, (_, index) => ({
      name: `check ${index}`,
      status: index < 10 ? ('passed' as const) : ('skipped' as const),
      message: null,
      line: null,
    }));
    renderPanel(applyEvent(running(), { type: 'requestFinished', result: result(LIST, { checks }) }, 3));
    const pill = document.querySelector('li[data-status] .pill');
    expect(pill?.textContent?.trim()).toBe('10/12');
    expect(pill?.classList.contains('ok')).toBe(false);
    expect(pill?.classList.contains('risk')).toBe(false);
    expect(pill?.querySelector('svg')).toBeNull();
  });

  it('puts the count of passed checks into the name of the row, since the pill itself is hidden', () => {
    renderPanel(finished());
    const names = [...document.querySelectorAll('li[data-status] > .row .name')].map((name) => name.querySelector('.visually-hidden')?.textContent);
    expect(names[0]).toContain('1 of 1 checks passed');
    expect(names[1]).toContain('0 of 1 checks passed');
    expect(names[2]).not.toMatch(/checks passed/);
  });

  it('leaves the pill out of assistive tech: the details of the row say it', () => {
    renderPanel(finished());
    const pills = document.querySelectorAll('.row .pill');
    expect(pills.length).toBeGreaterThan(0);
    for (const pill of pills) expect(pill.closest('[aria-hidden="true"]')).not.toBeNull();
  });
});

describe('RunnerPanel toolbar', () => {
  it('shows each action as an icon with a short label and keeps the full name for assistive tech and the tooltip', () => {
    renderPanel(finished());
    for (const [name, short] of [['Run again', 'Again'], ['Re-run failed', 'Failed'], ['Export JUnit', 'JUnit']] as const) {
      const button = screen.getByRole('button', { name });
      expect(button.textContent?.trim()).toBe(short);
      expect(tooltipOf(button)).toBe(name);
      expect(button.querySelector('svg[aria-hidden="true"]')).not.toBeNull();
    }
  });

  it('puts an icon on Cancel, Copy and the two switches', () => {
    renderPanel(running());
    expect(screen.getByRole('button', { name: 'Cancel' }).querySelector('svg')).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Copy the CLI command' }).querySelector('svg')).not.toBeNull();
    for (const label of ['Failures only', 'Stop at first failure']) {
      expect(screen.getByLabelText(label).closest('label')?.querySelector('svg')).not.toBeNull();
    }
  });
});

describe('RunnerPanel while running', () => {
  it('shows one segment per request, the running row and only Cancel', async () => {
    const props = renderPanel(running());
    const bar = screen.getByRole('progressbar', { name: '0 of 3 requests done' });
    expect(bar.querySelectorAll('.segment')).toHaveLength(3);
    expect([...bar.querySelectorAll('.segment')].map((segment) => segment.getAttribute('data-status'))).toEqual(['running', 'pending', 'pending']);
    expect(screen.getByRole('button', { name: /List books, running/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Run again' })).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(props.onCancel).toHaveBeenCalledOnce();
    expect(statusLive()).toBe('Running catalog.http');
  });

  it('shows the method from the plan before any outline is loaded', () => {
    const post = { ...planned('shelves/shelves.http#Create', 'Create a shelf', 'shelves/shelves.http'), method: 'POST' };
    renderPanel({ ...applyEvent(START, { type: 'runStarted', requests: [LIST, post] }, 1), runId: 'run-1' }, { requestFor: () => null });
    const methods = [...document.querySelectorAll('.method')].map((method) => method.textContent?.trim());
    expect(methods).toEqual(['GET', 'POST']);
  });
});

describe('RunnerPanel after the run', () => {
  it('groups results by file and expands failures only', () => {
    renderPanel(finished());
    const groups = screen.getAllByRole('heading', { level: 3 }).map((heading) => heading.textContent);
    expect(groups).toEqual(['catalog.http', 'shelves/shelves.http']);
    expect(screen.getByRole('button', { name: 'Details of List books' }).getAttribute('aria-expanded')).toBe('false');
    expect(screen.getByRole('button', { name: 'Details of Missing book' }).getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByText('expected 200, got 404')).toBeTruthy();
    expect(screen.getByText('connection refused: localhost:9')).toBeTruthy();
    expect(screen.queryByText('List books works')).toBeNull();
    expect(countsText()).toBe('1 passed · 1 failed · 1 error');
    expect(statusLive()).toBe('catalog.http finished: 1 passed · 1 failed · 1 error');
  });

  it('toggles the details of a passing row', async () => {
    renderPanel(finished());
    await fireEvent.click(screen.getByRole('button', { name: 'Details of List books' }));
    expect(screen.getByText('List books works')).toBeTruthy();
  });

  it('filters to failures only, a choice the runner keeps across reopening', async () => {
    const props = renderPanel(finished(), { failuresOnly: true });
    const filter = screen.getByRole('checkbox', { name: 'Failures only' }) as HTMLInputElement;
    expect(filter.checked).toBe(true);
    await fireEvent.click(filter);
    expect(props.onFailuresOnly).toHaveBeenCalledWith(false);
    expect(screen.queryByRole('button', { name: /List books, passed/ })).toBeNull();
    expect(screen.getByRole('button', { name: /Missing book, failed/ })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Unreachable mirror, error/ })).toBeTruthy();
  });

  it('says so when the filter leaves nothing', async () => {
    let view = applyEvent(START, { type: 'runStarted', requests: [LIST] }, 1);
    view = applyEvent(view, { type: 'requestFinished', result: result(LIST) }, 2);
    renderPanel({ ...applyEvent(view, { type: 'runFinished', summary: summary(0) }, 3), runId: 'run-2' });
    expect(screen.queryByText('No failures in this run.')).toBeNull();
    cleanup();
    renderPanel({ ...applyEvent(view, { type: 'runFinished', summary: summary(0) }, 3), runId: 'run-2' }, { failuresOnly: true });
    expect(screen.getByRole('button', { name: 'Re-run failed' }).hasAttribute('disabled')).toBe(true);
    expect(screen.getByText('No failures in this run.')).toBeTruthy();
  });

  it('wires the actions, the back link, bail and row clicks', async () => {
    const props = renderPanel(finished());
    await fireEvent.click(screen.getByRole('button', { name: 'Re-run failed' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Run again' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Export JUnit' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Back to the response (⎋)' }));
    await fireEvent.click(screen.getByRole('checkbox', { name: 'Stop at first failure' }));
    await fireEvent.click(screen.getByRole('button', { name: /Missing book, failed/ }));
    expect(props.onRerunFailed).toHaveBeenCalledOnce();
    expect(props.onRunAgain).toHaveBeenCalledOnce();
    expect(props.onExportJunit).toHaveBeenCalledOnce();
    expect(props.onBack).toHaveBeenCalledOnce();
    expect(props.onBail).toHaveBeenCalledWith(true);
    expect(props.onOpenRow).toHaveBeenCalledWith(MISSING);
  });

  it('shows the CLI command, copies it and confirms', async () => {
    const props = renderPanel(finished());
    expect(screen.getByText('relay run catalog.http --env local')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Copy the CLI command' }));
    expect(props.copy).toHaveBeenCalledWith('relay run catalog.http --env local');
    await waitFor(() => expect(screen.getByRole('status').textContent?.trim()).toBe('Copied'));
  });

  it('reports a failed copy', async () => {
    renderPanel(finished(), { copy: () => Promise.reject(new Error('denied')) });
    await fireEvent.click(screen.getByRole('button', { name: 'Copy the CLI command' }));
    await waitFor(() => expect(screen.getByRole('status').textContent?.trim()).toBe('Could not copy the command'));
  });

  it('keeps the results of a cancelled run and shows the not-run count', () => {
    let view = running();
    view = applyEvent(view, { type: 'requestFinished', result: result(LIST) }, 3);
    renderPanel(applyEvent(view, { type: 'runFinished', summary: summary(130) }, 4));
    expect(countsText()).toBe('1 passed · 2 not run Cancelled');
    expect(statusLive()).toBe('catalog.http cancelled: 1 passed · 2 not run');
    const bar = screen.getByRole('progressbar');
    expect(bar.getAttribute('aria-valuenow')).toBe('3');
    expect(within(bar).getAllByText('–', { exact: true, ignore: false })).toHaveLength(2);
  });

  it('says when bail stopped the run', () => {
    let view = applyEvent({ ...START, bail: true }, { type: 'runStarted', requests: [MISSING, LIST] }, 1);
    view = applyEvent(view, { type: 'requestFinished', result: result(MISSING, { checks: [{ name: 'x', status: 'failed', message: null, line: null }] }) }, 2);
    renderPanel(applyEvent(view, { type: 'runFinished', summary: summary(1) }, 3));
    expect(countsText()).toBe('1 failed · 1 not run Stopped at first failure');
  });
});

describe('RunnerPanel refusals', () => {
  it('shows "No requests found" with the path', () => {
    const view = refusedView({ ...START, paths: ['/w/empty'] }, { kind: 'usage.no_requests', message: 'no requests found in /w/empty' });
    renderPanel(view);
    expect(screen.getByRole('heading', { name: 'No requests found' })).toBeTruthy();
    expect(screen.getByText('/w/empty')).toBeTruthy();
    expect(statusLive()).toBe('empty was not run');
  });

  it('shows other refusals with their message', () => {
    renderPanel(refusedView(START, { kind: 'usage.bad', message: 'something is wrong' }));
    expect(screen.getByRole('heading', { name: 'Could not run catalog.http' })).toBeTruthy();
    expect(screen.getByText('something is wrong')).toBeTruthy();
  });
});

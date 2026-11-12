import { describe, expect, it, vi } from 'vitest';
import type { PlannedRequest, RequestResult, RunSummary } from '../ipc/contract';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { applyEvent, countRows, failedIds, groupRows, runOutcome, startView, type RunView } from './runner';

const CATALOG = `${MOCK_ROOT}/catalog.http`;
const SHELVES = `${MOCK_ROOT}/shelves`;

const settle = (ms = 30): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function setup(stepDelayMs = 0): Promise<{ app: AppState; mock: MockIpc }> {
  const mock = new MockIpc({ stepDelayMs });
  const app = new AppState(mock);
  await app.openFolder(MOCK_ROOT);
  app.workspace.selectEnvironment('local');
  return { app, mock };
}

async function finished(app: AppState): Promise<RunView> {
  await vi.waitFor(() => expect(app.runs.runner.run?.phase).toBe('finished'), { timeout: 3000 });
  return app.runs.runner.run!;
}

const planned = (id: string, file = 'a.http'): PlannedRequest => ({ id, file, line: 1, name: id, method: 'GET' });
const result = (id: string, patch: Partial<RequestResult> = {}): RequestResult => ({
  ...planned(id),
  request: { method: 'GET', url: 'http://x' },
  response: { status: 200, durationMs: 5, sizeBytes: 1 },
  checks: [],
  globalsSet: [],
  warnings: [],
  error: null,
  ...patch,
});
const summary = (exitCode: number): RunSummary => ({
  schemaVersion: 1,
  tool: { name: 'relay', version: 'test' },
  run: { startedAt: '', durationMs: 1, environment: null, workspace: '/', status: 'failed', exitCode, counts: { requests: 0, passed: 0, failed: 0, skipped: 0, errors: 0 } },
  results: [],
});

describe('runner view from events', () => {
  const start = startView({ paths: ['/w/a.http'], environment: 'local', requests: null, bail: false, startedAt: 0 });

  it('moves each row from pending to running to its result', () => {
    let view = applyEvent(start, { type: 'runStarted', requests: [planned('a#1'), planned('a#2'), planned('a#3')] }, 1);
    expect(view.phase).toBe('running');
    expect(view.rows.map((row) => row.status)).toEqual(['pending', 'pending', 'pending']);
    view = applyEvent(view, { type: 'requestStarted', request: planned('a#1') }, 2);
    expect(view.rows.map((row) => row.status)).toEqual(['running', 'pending', 'pending']);
    view = applyEvent(view, { type: 'requestFinished', result: result('a#1') }, 3);
    view = applyEvent(view, { type: 'requestStarted', request: planned('a#2') }, 4);
    const failedCheck = { name: 'ok', status: 'failed' as const, message: 'expected 200', line: 3 };
    view = applyEvent(view, { type: 'requestFinished', result: result('a#2', { checks: [failedCheck] }) }, 5);
    expect(view.rows.map((row) => row.status)).toEqual(['passed', 'failed', 'pending']);
    expect(runOutcome(view)).toBe('running');
  });

  it('keeps results of a cancelled run and counts what was not run', () => {
    let view = applyEvent(start, { type: 'runStarted', requests: [planned('a#1'), planned('a#2'), planned('a#3')] }, 1);
    view = applyEvent(view, { type: 'requestFinished', result: result('a#1') }, 2);
    view = applyEvent(view, { type: 'requestStarted', request: planned('a#2') }, 3);
    view = applyEvent(view, { type: 'runFinished', summary: summary(130) }, 4);
    expect(view.cancelled).toBe(true);
    expect(view.finishedAt).toBe(4);
    expect(view.rows.map((row) => row.status)).toEqual(['passed', 'notRun', 'notRun']);
    expect(countRows(view.rows)).toMatchObject({ total: 3, passed: 1, notRun: 2, pending: 0 });
    expect(runOutcome(view)).toBe('cancelled');
  });

  it('marks transport errors as errors and collects failed ids for re-run', () => {
    let view = applyEvent(start, { type: 'runStarted', requests: [planned('a#1'), planned('a#2'), planned('b#1', 'b.http')] }, 1);
    view = applyEvent(view, { type: 'requestFinished', result: result('a#1', { error: { kind: 'transport.refused', message: 'refused' } }) }, 2);
    view = applyEvent(view, { type: 'requestFinished', result: result('a#2') }, 3);
    view = applyEvent(view, { type: 'requestFinished', result: result('b#1', { file: 'b.http', checks: [{ name: 'c', status: 'failed', message: null, line: null }] }) }, 4);
    view = applyEvent(view, { type: 'runFinished', summary: summary(2) }, 5);
    expect(view.rows.map((row) => row.status)).toEqual(['error', 'passed', 'failed']);
    expect(failedIds(view)).toEqual(['a#1', 'b#1']);
    expect(runOutcome(view)).toBe('failed');
  });

  it('groups rows by file in plan order and filters to failures', () => {
    let view = applyEvent(start, { type: 'runStarted', requests: [planned('a#1'), planned('a#2'), planned('b#1', 'b.http')] }, 1);
    view = applyEvent(view, { type: 'requestFinished', result: result('a#1', { error: { kind: 'transport.refused', message: '' } }) }, 2);
    expect(groupRows(view.rows, false).map((group) => [group.file, group.rows.length])).toEqual([
      ['a.http', 2],
      ['b.http', 1],
    ]);
    expect(groupRows(view.rows, true).map((group) => [group.file, group.rows.map((row) => row.planned.id)])).toEqual([['a.http', ['a#1']]]);
  });
});

describe('runner store', () => {
  it('runs the active file, opens the runner and records the CLI command', async () => {
    const { app } = await setup();
    await app.tabs.open(CATALOG, false);
    await app.runs.testFile();
    expect(app.runs.runner.open).toBe(true);
    const run = await finished(app);
    expect(run.label).toBe('catalog.http');
    expect(run.environment).toBe('local');
    expect(run.rows.map((row) => row.status)).toEqual(['passed', 'passed', 'passed', 'failed']);
    await vi.waitFor(() => expect(app.runs.runner.run?.command).toBe('relay run catalog.http --env local'));
    expect(app.workspace.glyph(app.workspace.fileByPath(CATALOG)!)).toBe('failed');
    expect(app.runs.runner.testing).toBe(false);
  });

  it('shows rows as running while the run is in progress', async () => {
    const { app } = await setup(200);
    await app.runs.runner.test([CATALOG]);
    await vi.waitFor(() => expect(app.runs.runner.run?.rows.map((row) => row.status)).toEqual(['running', 'pending', 'pending', 'pending']), { interval: 5 });
    expect(app.runs.runner.testing).toBe(true);
    await finished(app);
  });

  it('re-runs only the failed requests', async () => {
    const { app, mock } = await setup();
    await app.runs.runner.test([CATALOG]);
    await finished(app);
    const run = vi.spyOn(mock, 'run');
    await app.runs.runner.rerunFailed();
    expect(run).toHaveBeenCalledWith(
      expect.objectContaining({ paths: [CATALOG], requests: ['catalog.http#Missing book'] }),
      expect.any(Function),
    );
    const rerun = await finished(app);
    expect(rerun.rows.map((row) => row.planned.id)).toEqual(['catalog.http#Missing book']);
  });

  it('runs again with all requests and passes bail', async () => {
    const { app, mock } = await setup();
    await app.runs.runner.test([SHELVES]);
    await finished(app);
    app.runs.runner.bail = true;
    const run = vi.spyOn(mock, 'run');
    await app.runs.runner.runAgain();
    expect(run.mock.calls[0][0]).toMatchObject({ paths: [SHELVES], bail: true });
    expect(run.mock.calls[0][0].requests).toBeUndefined();
  });

  it('stops at the first failure with bail and counts the rest as not run', async () => {
    const { app } = await setup();
    app.runs.runner.bail = true;
    await app.runs.runner.test([MOCK_ROOT]);
    const run = await finished(app);
    const counts = countRows(run.rows);
    expect(counts.notRun).toBeGreaterThan(0);
    expect(counts.failed + counts.errors).toBe(1);
    expect(run.cancelled).toBe(false);
  });

  it('cancels a run, keeps its results and counts the requests not run', async () => {
    const { app } = await setup(200);
    await app.runs.runner.test([CATALOG]);
    await vi.waitFor(() => expect(app.runs.runner.run?.rows[0]?.status).toBe('running'), { interval: 5 });
    await app.runs.runner.cancel();
    const run = await finished(app);
    expect(run.cancelled).toBe(true);
    expect(run.rows[0].status).toBe('passed');
    expect(countRows(run.rows).notRun).toBe(3);
  });

  it('shows a folder without requests in the runner, not as a toast', async () => {
    const { app } = await setup();
    await app.runs.runner.test([`${MOCK_ROOT}/empty`]);
    expect(app.runs.runner.open).toBe(true);
    expect(app.runs.runner.run?.phase).toBe('refused');
    expect(app.runs.runner.run?.refusal?.kind).toBe('usage.no_requests');
    expect(app.toasts.items).toEqual([]);
    expect(app.runs.runner.testing).toBe(false);
  });

  it('asks before a production run and keeps the re-run ids through the confirmation', async () => {
    const { app, mock } = await setup();
    app.workspace.selectEnvironment('production');
    await app.runs.runner.test([SHELVES], ['shelves/shelves.http#Create a shelf']);
    expect(app.runs.confirmation).toMatchObject({ kind: 'run', paths: [SHELVES], requests: ['shelves/shelves.http#Create a shelf'] });
    expect(app.runs.runner.open).toBe(false);
    const run = vi.spyOn(mock, 'run');
    app.runs.confirm();
    await settle();
    expect(run).toHaveBeenCalledWith(expect.objectContaining({ confirmedProduction: true, requests: ['shelves/shelves.http#Create a shelf'] }), expect.any(Function));
    expect(app.runs.runner.open).toBe(true);
  });

  it('exports the JUnit report of a finished run and shows the path', async () => {
    const { app, mock } = await setup();
    await app.runs.runner.test([CATALOG]);
    const run = await finished(app);
    const exportJunit = vi.spyOn(mock, 'exportJunit');
    await app.runs.runner.exportJunit();
    expect(exportJunit).toHaveBeenCalledWith(run.runId);
    expect(app.toasts.items.map((toast) => [toast.title, toast.message])).toContainEqual(['JUnit report saved', '/Users/mock/Downloads/report.xml']);
  });

  it('closes and reopens the last run', async () => {
    const { app } = await setup();
    app.runs.runner.show();
    expect(app.runs.runner.open).toBe(false);
    await app.runs.runner.test([CATALOG]);
    await finished(app);
    app.runs.runner.close();
    expect(app.runs.runner.open).toBe(false);
    app.runs.runner.show();
    expect(app.runs.runner.open).toBe(true);
  });

  it('opens the file of a row at its request', async () => {
    const { app } = await setup();
    await app.runs.runner.test([CATALOG]);
    const run = await finished(app);
    const missing = run.rows[3].planned;
    expect(app.runs.runner.requestFor(missing)?.method).toBe('GET');
    const opened = await app.runs.runner.openRow(missing);
    expect(app.tabs.activePath).toBe(CATALOG);
    expect(app.tabs.reveal).toMatchObject({ path: CATALOG, index: opened?.index });
    expect(app.tabs.active?.outline?.requests.find((r) => r.index === opened?.index)?.name).toBe('Missing book');
  });
});

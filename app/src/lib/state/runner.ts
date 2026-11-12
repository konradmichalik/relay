// The runner view of one run (concept §6.3, §6.7 "Runner"): rows from the plan, each changing from
// pending to running to its result as the events arrive. Pure functions, the store keeps the value.
import type { PlannedRequest, RequestResult, RunEvent, RunSummary, StartError } from '../ipc/contract';
import { fileName } from './files';
import { resultPassed } from './glyphs';

export type RowStatus = 'pending' | 'running' | 'passed' | 'failed' | 'error' | 'notRun';

export interface RunnerRow {
  planned: PlannedRequest;
  status: RowStatus;
  result: RequestResult | null;
}

export type RunPhase = 'starting' | 'running' | 'finished' | 'refused';

export interface RunView {
  /** Absolute files or folders, as passed to `ipc.run`. */
  paths: string[];
  /** File or folder names, for the header and announcements. */
  label: string;
  environment: string | null;
  /** Only these ids were run (re-run failed). */
  requests: string[] | null;
  bail: boolean;
  phase: RunPhase;
  runId: string | null;
  rows: RunnerRow[];
  summary: RunSummary | null;
  cancelled: boolean;
  refusal: StartError | null;
  startedAt: number;
  finishedAt: number | null;
  /** The equivalent `relay run` command line, `null` until the backend returned it. */
  command: string | null;
}

export interface RunCounts {
  total: number;
  passed: number;
  failed: number;
  errors: number;
  pending: number;
  notRun: number;
}

export type RunOutcome = 'running' | 'passed' | 'failed' | 'cancelled' | 'refused';

/** Glyphs carry the meaning, the colour only reinforces it (concept §6.4). */
export const ROW_GLYPHS: Record<RowStatus, string> = {
  pending: '○',
  running: '◌',
  passed: '✓',
  failed: '✕',
  error: '!',
  notRun: '–',
};

export const OUTCOME_GLYPHS: Record<RunOutcome, string> = {
  running: '◌',
  passed: '✓',
  failed: '✕',
  cancelled: '–',
  refused: '!',
};

export interface RunStart {
  paths: string[];
  environment: string | null;
  requests: string[] | null;
  bail: boolean;
  startedAt: number;
}

export function runLabel(paths: readonly string[]): string {
  return paths.map(fileName).join(', ');
}

export function startView(start: RunStart): RunView {
  return {
    ...start,
    label: runLabel(start.paths),
    phase: 'starting',
    runId: null,
    rows: [],
    summary: null,
    cancelled: false,
    refusal: null,
    finishedAt: null,
    command: null,
  };
}

export function refusedView(start: RunStart, error: StartError): RunView {
  return { ...startView(start), phase: 'refused', refusal: error, finishedAt: start.startedAt };
}

/** A request error (transport, resolve, script) is an error; a failed check is a failure. */
export function resultStatus(result: RequestResult): 'passed' | 'failed' | 'error' {
  if (result.error !== null) {
    return 'error';
  }
  return resultPassed(result) ? 'passed' : 'failed';
}

function updateRow(rows: RunnerRow[], id: string, patch: Partial<RunnerRow>): RunnerRow[] {
  return rows.map((row) => (row.planned.id === id ? { ...row, ...patch } : row));
}

export function applyEvent(view: RunView, event: RunEvent, now: number): RunView {
  switch (event.type) {
    case 'runStarted':
      return { ...view, phase: 'running', rows: event.requests.map((planned) => ({ planned, status: 'pending', result: null })) };
    case 'requestStarted':
      return { ...view, rows: updateRow(view.rows, event.request.id, { status: 'running' }) };
    case 'requestFinished':
      return { ...view, rows: updateRow(view.rows, event.result.id, { status: resultStatus(event.result), result: event.result }) };
    case 'runFinished': {
      // Cancelled or stopped by bail: what never got a result was not run.
      const rows = view.rows.map((row): RunnerRow => (row.result === null ? { ...row, status: 'notRun' } : row));
      return { ...view, phase: 'finished', rows, summary: event.summary, cancelled: event.summary.run.exitCode === 130, finishedAt: now };
    }
    default:
      return view;
  }
}

export function countRows(rows: readonly RunnerRow[]): RunCounts {
  const count = (status: RowStatus): number => rows.filter((row) => row.status === status).length;
  return {
    total: rows.length,
    passed: count('passed'),
    failed: count('failed'),
    errors: count('error'),
    pending: count('pending') + count('running'),
    notRun: count('notRun'),
  };
}

export function isFailure(row: RunnerRow): boolean {
  return row.status === 'failed' || row.status === 'error';
}

/** Ids for "Re-run failed": failed checks and errors, in plan order. */
export function failedIds(view: RunView): string[] {
  return view.rows.filter(isFailure).map((row) => row.planned.id);
}

export interface RowGroup {
  file: string;
  rows: RunnerRow[];
}

/** Rows grouped by file in plan order; `failuresOnly` hides passing, pending and not-run rows. */
export function groupRows(rows: readonly RunnerRow[], failuresOnly: boolean): RowGroup[] {
  const shown = failuresOnly ? rows.filter(isFailure) : rows;
  return shown.reduce<RowGroup[]>((groups, row) => {
    const last = groups.at(-1);
    return last && last.file === row.planned.file
      ? [...groups.slice(0, -1), { ...last, rows: [...last.rows, row] }]
      : [...groups, { file: row.planned.file, rows: [row] }];
  }, []);
}

export function runOutcome(view: RunView): RunOutcome {
  if (view.phase === 'refused') return 'refused';
  if (view.phase !== 'finished') return 'running';
  if (view.cancelled) return 'cancelled';
  return view.rows.some(isFailure) ? 'failed' : 'passed';
}

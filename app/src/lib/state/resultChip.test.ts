import { describe, expect, it } from 'vitest';
import type { Check, RequestResult } from '../ipc/contract';
import { resultChip } from './resultChip';

const check = (status: Check['status']): Check => ({ name: 'c', status, message: null, line: null });
const result = (over: Partial<RequestResult> = {}): RequestResult => ({
  id: 'a.http#Login',
  file: 'a.http',
  line: 3,
  name: 'Login',
  request: { method: 'POST', url: 'http://h/login' },
  response: { status: 200, durationMs: 184, sizeBytes: 10 },
  checks: [check('passed'), check('passed')],
  globalsSet: [],
  warnings: [],
  error: null,
  ...over,
});

describe('resultChip, the summary in the header of a request block', () => {
  it('reads status, time and checks, and is green when all passed', () => {
    const chip = resultChip(result());
    expect(chip).toMatchObject({ tone: 'ok', text: '200 · 184 ms · 2/2' });
    expect(chip.label).toBe('Last result: status 200, 184 ms, 2 of 2 checks passed');
  });

  it('is red when a check failed or the status is an error, and counts the passed ones', () => {
    expect(resultChip(result({ checks: [check('passed'), check('failed')] }))).toMatchObject({ tone: 'risk', text: '200 · 184 ms · 1/2' });
    expect(resultChip(result({ response: { status: 404, durationMs: 1500, sizeBytes: 1 }, checks: [] }))).toMatchObject({ tone: 'risk', text: '404 · 1.5 s' });
  });

  it('leaves the checks out when the request has none', () => {
    const chip = resultChip(result({ checks: [] }));
    expect(chip.text).toBe('200 · 184 ms');
    expect(chip.label).toBe('Last result: status 200, 184 ms, no checks');
  });

  it('says "not sent" when there was no response', () => {
    expect(resultChip(result({ response: null, checks: [], error: { kind: 'transport.refused', message: 'refused' } }))).toMatchObject({ tone: 'risk', text: 'Not sent' });
  });
});

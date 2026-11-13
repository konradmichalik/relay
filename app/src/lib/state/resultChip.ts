// The summary of a request's latest result that its block header shows next to Send (Signal
// boards): "200 · 184 ms · 2/2", green when everything passed, red otherwise.
import { t } from '../i18n';
import type { RequestResult } from '../ipc/contract';
import { formatDuration } from '../response/format';

export interface ResultChip {
  tone: 'ok' | 'risk';
  /** What the chip shows. */
  text: string;
  /** The full sentence for assistive tech and the tooltip. */
  label: string;
}

export function resultChip(result: RequestResult): ResultChip {
  const response = result.response;
  if (!response) {
    return { tone: 'risk', text: t('editor.result.notSent'), label: t('editor.result.notSent.label') };
  }
  const total = result.checks.length;
  const passed = result.checks.filter((check) => check.status === 'passed').length;
  const failed = result.checks.some((check) => check.status === 'failed');
  const duration = formatDuration(response.durationMs);
  const parts = [String(response.status), duration];
  if (total > 0) parts.push(`${passed}/${total}`);
  const checks = total > 0 ? t('editor.result.checks', { passed: String(passed), total: String(total) }) : t('editor.result.noChecks');
  return {
    tone: failed || result.error !== null || response.status >= 400 ? 'risk' : 'ok',
    text: parts.join(' · '),
    label: t('editor.result.label', { status: String(response.status), duration, checks }),
  };
}

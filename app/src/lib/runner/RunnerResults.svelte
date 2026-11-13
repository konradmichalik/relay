<script lang="ts">
  // Results grouped by file in plan order. Failed checks and errors are expanded under their row,
  // passing rows stay collapsed. Rows are not live regions; the panel announces start and outcome.
  import { t } from '../i18n';
  import type { PlannedRequest, RequestOutline } from '../ipc/contract';
  import { formatDuration } from '../response/format';
  import { errorLook, methodColor } from '../response/status';
  import { requestPath } from '../state/files';
  import { groupRows, isFailure, ROW_GLYPHS, type RunnerRow } from '../state/runner';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    rows,
    failuresOnly,
    requestFor,
    onOpenRow,
  }: {
    rows: RunnerRow[];
    failuresOnly: boolean;
    requestFor: (planned: PlannedRequest) => RequestOutline | null;
    onOpenRow: (planned: PlannedRequest) => void;
  } = $props();

  const groups = $derived(groupRows(rows, failuresOnly));
  /** Rows the user opened or closed; the rest follow "failures open, passes closed". */
  let toggled = $state<Record<string, boolean>>({});

  function hasDetails(row: RunnerRow): boolean {
    return row.result !== null && (row.result.error !== null || row.result.checks.length > 0);
  }

  function expanded(row: RunnerRow): boolean {
    return toggled[row.planned.id] ?? isFailure(row);
  }

  /** The checks of a finished row as "passed/total"; `null` when the request had none. */
  function checks(row: RunnerRow): { text: string; tone: 'ok' | 'risk' | 'neutral'; passed: number; total: number } | null {
    const list = row.result?.checks ?? [];
    if (list.length === 0) return null;
    const passed = list.filter((check) => check.status === 'passed').length;
    const failed = list.some((check) => check.status === 'failed');
    return { text: `${passed}/${list.length}`, tone: failed ? 'risk' : passed === list.length ? 'ok' : 'neutral', passed, total: list.length };
  }

  function describe(row: RunnerRow): { method: string | null; label: string; url: string | null } {
    const outline = requestFor(row.planned);
    const url = row.result?.request?.url ?? outline?.url ?? null;
    const label = row.planned.name ?? (url ? requestPath(url) : `#${row.planned.line}`);
    return { method: row.result?.request?.method ?? row.planned.method ?? outline?.method ?? null, label, url };
  }
</script>

{#if groups.length === 0}
  <p class="empty">{t('runner.noFailures')}</p>
{/if}
{#each groups as group (group.file)}
  <section class="group" aria-labelledby={`runner-file-${group.file}`}>
    <h3 id={`runner-file-${group.file}`}>{group.file}</h3>
    <ul>
      {#each group.rows as row (row.planned.id)}
        {@const info = describe(row)}
        {@const open = hasDetails(row) && expanded(row)}
        {@const summary = checks(row)}
        <li data-status={row.status}>
          <div class="row" class:rl-in={row.result !== null}>
            {#if hasDetails(row)}
              <button
                type="button"
                class="toggle"
                aria-expanded={open}
                aria-label={t('runner.row.details', { name: info.label })}
                onclick={() => (toggled = { ...toggled, [row.planned.id]: !open })}
              >
                <Icon name={open ? 'chevron-down' : 'chevron-right'} size={12} />
              </button>
            {:else}
              <span class="toggle" aria-hidden="true"></span>
            {/if}
            <button type="button" class="open" use:tooltip={info.url ?? t('runner.row.open')} onclick={() => onOpenRow(row.planned)}>
              <span class="glyph" data-status={row.status} aria-hidden="true">
                {#if row.status === 'running'}
                  <Icon name="loader-2" size={12} class="rl-spin" />
                {:else}
                  {ROW_GLYPHS[row.status]}
                {/if}
              </span>
              <span class="method" data-method={info.method ? methodColor(info.method) : 'other'}>{info.method ?? ''}</span>
              <span class="name">{info.label}<span class="visually-hidden">, {t(`runner.status.${row.status}`)}{#if summary}, {t('editor.result.checks', { passed: String(summary.passed), total: String(summary.total) })}{/if}</span></span>
              {#if row.result?.response}
                <span class="measure">{row.result.response.status}</span>
                <span class="measure">{formatDuration(row.result.response.durationMs)}</span>
              {/if}
              <!-- A fixed slot keeps the columns of status and time in line for rows without checks. -->
              <span class="slot" aria-hidden="true">
                {#if summary}
                  <span class="pill" class:ok={summary.tone === 'ok'} class:risk={summary.tone === 'risk'}>
                    {#if summary.tone !== 'neutral'}<Icon name={summary.tone === 'risk' ? 'x' : 'check'} size={10} stroke={3} />{/if}{summary.text}
                  </span>
                {/if}
              </span>
            </button>
          </div>
          {#if open && row.result}
            <ul class="details selectable">
              {#if row.result.error}
                <li class="detail error">
                  <span class="glyph" data-status="error" aria-hidden="true">!</span>
                  <span><strong>{t(errorLook(row.result.error, info.url ?? '').title)}</strong> {row.result.error.message}</span>
                </li>
              {/if}
              {#each row.result.checks as check, index (index)}
                <li class="detail" data-check={check.status}>
                  <span class="glyph" data-status={check.status === 'skipped' ? 'notRun' : check.status} aria-hidden="true">
                    {check.status === 'passed' ? '✓' : check.status === 'failed' ? '✕' : '–'}
                  </span>
                  <span>
                    {check.name}<span class="visually-hidden">, {check.status === 'skipped' ? t('runner.check.skipped') : t(`runner.status.${check.status}`)}</span>
                    {#if check.message}<span class="message">{check.message}</span>{/if}
                  </span>
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .empty {
    margin: 0;
    padding: 16px;
    color: var(--muted);
    font-size: var(--text-m);
  }

  .group + .group {
    border-top: 1px solid var(--line);
  }

  h3 {
    margin: 0;
    padding: 8px 16px 4px;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .row {
    display: flex;
    align-items: center;
    padding: 0 8px 0 4px;
  }

  .toggle {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: var(--row-height);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
  }

  .open {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: var(--row-height);
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--ink);
    text-align: left;
    font-size: var(--text-m);
  }

  .open:hover {
    background: var(--raised);
  }

  .slot {
    display: flex;
    flex: 0 0 auto;
    justify-content: flex-end;
    min-width: 52px;
  }

  .pill {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 8px;
    border-radius: 999px;
    background: var(--selection);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .pill.ok {
    background: color-mix(in srgb, var(--ok) 12%, transparent);
    color: var(--ok-text);
  }

  .pill.risk {
    background: color-mix(in srgb, var(--risk) 12%, transparent);
    color: var(--risk-text);
  }

  .glyph {
    flex: 0 0 12px;
    text-align: center;
    font-weight: 700;
  }

  .glyph :global(svg) {
    display: block;
    margin: 0 auto;
  }

  .glyph[data-status='passed'] {
    color: var(--ok-text);
  }

  .glyph[data-status='failed'],
  .glyph[data-status='error'] {
    color: var(--risk-text);
  }

  .glyph[data-status='running'] {
    color: var(--ink);
  }

  .glyph[data-status='pending'],
  .glyph[data-status='notRun'] {
    color: var(--muted);
  }

  .method {
    flex: 0 0 48px;
    font-family: var(--font-code);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  li[data-status='notRun'] .name,
  li[data-status='pending'] .name {
    color: var(--muted);
  }

  .measure {
    flex: 0 0 auto;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .details {
    margin: 0 8px 6px 44px;
    padding: 6px 8px;
    border-left: 2px solid var(--line);
    font-size: var(--text-m);
  }

  .detail {
    display: flex;
    gap: 8px;
    padding: 2px 0;
    color: var(--text);
  }

  .detail .glyph {
    flex-basis: 12px;
  }

  .detail strong {
    color: var(--ink);
    font-weight: 600;
  }

  .message {
    display: block;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
    overflow-wrap: anywhere;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>

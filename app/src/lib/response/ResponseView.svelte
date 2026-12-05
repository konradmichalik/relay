<script lang="ts">
  import { locale, t } from '../i18n';
  import ChecksLine from './ChecksLine.svelte';
  import ResponseFooter from './ResponseFooter.svelte';
  import SchemaLine from './SchemaLine.svelte';
  import type { BodySource } from '../ipc/contract';
  import { headerValue, suggestedFileName } from './contentType';
  import type { DiffTab } from './diff';
  import { formatDuration, formatSize } from './format';
  import RedirectChain from './RedirectChain.svelte';
  import ResponseBody from './ResponseBody.svelte';
  import { shownLabel, type Shown } from './shown';
  import StateNote from './StateNote.svelte';
  import { errorLook, hostOf, statusTone } from './status';
  import StatusRow from './StatusRow.svelte';
  import Timing from './Timing.svelte';
  import type { SpecView } from '../views';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    shown,
    onLatest,
    onSaveBody,
    onShowFile,
    onInsertSchemaCheck,
    spec = null,
    diffTab = null,
  }: {
    shown: Shown;
    onLatest: () => void;
    onSaveBody: (source: BodySource, suggestedName: string) => void;
    /** Show the handler file of a script error at its line. */
    onShowFile?: (file: string, line: number | null) => void;
    onInsertSchemaCheck?: () => void;
    spec?: SpecView | null;
    diffTab?: DiffTab | null;
  } = $props();

  const id = $props.id();
  let timingOpen = $state(false);
  // The deviation the schema line asked to show; `seq` repeats a jump to the same field.
  let reveal = $state<{ pointer: string; seq: number } | null>(null);
  const deviations = $derived(shown.schema?.deviations ?? []);
  $effect(() => {
    void shown.bodyUrl;
    reveal = null;
  });
  const look = $derived(shown.error ? errorLook(shown.error, shown.url) : null);
  const scriptLocation = $derived.by(() => {
    const where = shown.error?.location;
    return where ? (where.line === null ? where.file : `${where.file}:${where.line}`) : null;
  });
  const save = $derived.by(() => {
    const source = shown.bodySource;
    if (!source) {
      return null;
    }
    const name = suggestedFileName(shown.url, headerValue(shown.headers, 'content-type'));
    return () => onSaveBody(source, name);
  });
  const scriptFailed = $derived(look?.scope === 'script');
  const location = $derived(
    shown.status !== null && shown.status >= 300 && shown.status < 400 ? headerValue(shown.headers, 'location') : null,
  );
  const label = $derived(shownLabel(shown));
  const hero = $derived(shown.status !== null);
  // The phases as a small chart next to the live time; history keeps only the total.
  const spark = $derived.by(() => {
    const t0 = shown.timings;
    if (!t0) return [];
    const values = [t0.dnsMs, t0.connectMs, t0.tlsMs, t0.firstByteMs, t0.downloadMs].flatMap((ms, index) => (ms === null ? [] : [{ ms, wait: index === 3 }]));
    const max = Math.max(...values.map((value) => value.ms), 1);
    return values.map(({ ms, wait }) => ({ height: Math.max(3, Math.round((ms / max) * 12)), wait }));
  });
  // The checks at a glance; the line below the body keeps the details and tells assistive tech.
  const pill = $derived.by(() => {
    const total = shown.checks.length;
    if (total === 0) return null;
    const passedCount = shown.checks.filter((check) => check.status === 'passed').length;
    const failedCount = shown.checks.filter((check) => check.status === 'failed').length;
    return { tone: failedCount > 0 ? 'risk' : passedCount === total ? 'ok' : 'neutral', passed: passedCount, total };
  });
  const tone = $derived(shown.status !== null ? statusTone(shown.status) : look ? 'risk' : 'neutral');
  const when = $derived(
    shown.past
      ? new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'medium' }).format(shown.past.timestampMs)
      : null,
  );
</script>

<StatusRow {tone} {label} words={shown.status === null}>
  {#snippet extra()}
    {#if scriptFailed && shown.status !== null}
      <span class="aborted">{t('response.error.handlerAborted')}</span>
    {/if}
  {/snippet}
  {#if shown.durationMs !== null}
    <span class="measure">
      <span class="line">
        {#if hero}<span class="lead" use:tooltip={t('response.measure.time')}><Icon name="clock" size={12} /></span>{/if}
        {#if shown.timings}
          <button
            type="button"
            class="duration"
            class:open={timingOpen}
            aria-expanded={timingOpen}
            aria-controls="{id}-timing"
            aria-label={t('response.timing.label', { duration: formatDuration(shown.durationMs) })}
            use:tooltip={t('response.timing.toggle')}
            onclick={() => (timingOpen = !timingOpen)}>{formatDuration(shown.durationMs)}</button
          >
          {#if hero && spark.length > 0}
            <span class="spark" aria-hidden="true">
              {#each spark as bar, index (index)}<span class:wait={bar.wait} style:height="{bar.height}px"></span>{/each}
            </span>
          {/if}
        {:else}
          <span class="value">{formatDuration(shown.durationMs)}</span>
        {/if}
        {#if hero}<span class="caption">{t('response.measure.time')}</span>{/if}
      </span>
    </span>
  {/if}
  {#if shown.sizeBytes !== null}
    <span class="measure">
      <span class="line">
        {#if hero}<span class="lead" use:tooltip={t('response.measure.size')}><Icon name="file" size={12} /></span>{/if}
        <span class="value">{formatSize(shown.sizeBytes)}</span>
        {#if hero}<span class="caption">{t('response.measure.size')}</span>{/if}
      </span>
    </span>
  {/if}
  {#if hero && pill}
    <span class="pill {pill.tone}" aria-hidden="true">
      <Icon name={pill.tone === 'risk' ? 'x' : 'check'} size={11} stroke={3} />
      {t('response.pill.checks', { passed: String(pill.passed), total: String(pill.total) })}
    </span>
  {/if}
</StatusRow>

{#if timingOpen && shown.timings}
  <Timing timings={shown.timings} id="{id}-timing" />
{/if}

{#if shown.past}
  <div class="past">
    <span>
      {t('response.history.past', { time: when ?? '' })}{#if shown.past.environment}
        · {shown.past.environment}{/if}
    </span>
    <button type="button" onclick={onLatest}>{t('response.history.latest')}</button>
  </div>
{/if}

{#if shown.error && look && shown.status === null}
  <StateNote detail={shown.error.message}>
    {look.hint ? t(look.hint, { host: hostOf(shown.url) }) : t('response.error.noResponse')}
  </StateNote>
{:else if shown.error && scriptFailed}
  <StateNote detail={shown.error.message}>
    {#if scriptLocation}{t('response.error.location')} <code>{scriptLocation}</code>. {/if}{#if onShowFile && shown.error.location}{@const where = shown.error.location}<button type="button" class="show-file" onclick={() => onShowFile(where.file, where.line)}>{t('editor.file.show')}</button> {/if}{t('response.error.script.hint')}
  </StateNote>
{:else if shown.status === null}
  <StateNote>{t('response.cancelled.hint')}</StateNote>
{/if}

{#if shown.redirects.length > 0 && shown.status !== null}
  <RedirectChain redirects={shown.redirects} status={shown.status} />
{/if}

{#if location}
  <p class="redirect">{t('response.redirect', { location })}</p>
{/if}

{#if shown.status !== null}
  <ResponseBody
    status={shown.status}
    headers={shown.headers}
    bodyUrl={shown.bodyUrl}
    bodyTruncated={shown.bodyTruncated}
    onSave={save}
    {spec}
    {deviations}
    {reveal}
    diff={diffTab}
    onReveal={(pointer) => (reveal = { pointer, seq: (reveal?.seq ?? 0) + 1 })}
  />
{:else}
  <div class="spacer"></div>
{/if}

<SchemaLine
  schema={shown.schema}
  status={shown.status}
  onInsertCheck={onInsertSchemaCheck}
  onReveal={shown.status !== null ? (pointer) => (reveal = { pointer, seq: (reveal?.seq ?? 0) + 1 }) : undefined}
/>
<ChecksLine checks={shown.checks} />
<ResponseFooter globals={shown.globalsSet} at={shown.at} />

<style>
  .show-file {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--action);
    font: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .aborted {
    margin-left: -8px;
    font-family: var(--font-ui);
    font-weight: 600;
    color: var(--risk-text);
  }

  .value {
    color: var(--ink);
    font-weight: 600;
    line-height: 16px;
  }

  .measure {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 1px;
    line-height: 1.2;
  }

  /* One fixed height for the value line, so time with its chart and size sit on the same line. */
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 16px;
  }

  .lead {
    display: inline-flex;
    color: var(--muted);
  }

  /* The name stays for assistive tech; the icon in front of the value says it to the eye. */
  .caption {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .spark {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    height: 12px;
  }

  .spark span {
    width: 3px;
    border-radius: 1px;
    background: var(--muted);
  }

  .spark span.wait {
    background: var(--action);
  }

  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 10px;
    border-radius: 999px;
    background: var(--selection);
    color: var(--ink);
    font-family: var(--font-ui);
    font-size: var(--text-m);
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

  @media (forced-colors: active) {
    .pill {
      border: 1px solid CanvasText;
      background: Canvas;
      color: CanvasText;
    }

    .spark span {
      background: CanvasText;
    }
  }

  .duration {
    height: 16px;
    margin: 0 -6px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    font-family: var(--font-code);
    font-size: var(--text-m);
    line-height: 16px;
    color: var(--text);
    text-decoration: underline dotted var(--muted);
    text-underline-offset: 3px;
  }

  .duration.open {
    background: var(--selection);
    text-decoration: none;
  }

  .past {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .past button {
    margin-left: auto;
    height: 24px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 500;
  }

  .redirect {
    margin: 0;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--warn-text);
    overflow-wrap: anywhere;
  }

  .spacer {
    flex: 1;
  }
</style>

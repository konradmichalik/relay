<script lang="ts">
  import { t } from '../i18n';
  import Actions from './Actions.svelte';
  import { mediaType, type BodyKind, type BodyView } from './contentType';
  import CodeView from './CodeView.svelte';
  import type { BodySchema } from './bodyHover';
  import type { BodyDeviation } from './deviations';
  import { CODE_VIEW_LIMIT, HEX_LIMIT, VALIDATE_LIMIT, dataUrl, decodeText, formatJson, formatSize, formatXml, hexDump } from './format';

  let {
    bytes,
    kind,
    view,
    contentType,
    onView,
    schema = null,
    deviations = [],
    reveal = null,
  }: {
    bytes: Uint8Array;
    kind: BodyKind;
    view: BodyView;
    contentType: string | null;
    onView: (view: BodyView) => void;
    /** The documented schema of a JSON body, for the hover. */
    schema?: BodySchema | null;
    /** Schema deviations of a JSON body and the one to reveal (CodeView). */
    deviations?: BodyDeviation[];
    reveal?: { pointer: string; seq: number } | null;
  } = $props();

  // Each view derives its own output, and Svelte only computes deriveds that are read, so a hidden
  // view never formats anything.
  const text = $derived(decodeText(bytes, CODE_VIEW_LIMIT));
  const json = $derived.by(() => {
    const head = decodeText(bytes, VALIDATE_LIMIT);
    const formatted = formatJson(head.value, !head.truncated, CODE_VIEW_LIMIT);
    return formatted && { value: formatted.value.map((segment) => segment.text).join(''), truncated: formatted.truncated };
  });
  const xml = $derived(formatXml(text.value, CODE_VIEW_LIMIT));
  const hex = $derived(hexDump(bytes));
  const type = $derived(mediaType(contentType) || 'application/octet-stream');
  const image = $derived(dataUrl(bytes, type));
  // The preview runs without scripts (sandbox="") and without network: the CSP blocks every fetch.
  const html = $derived(
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">` +
      decodeText(bytes, 5 * 1024 * 1024).value,
  );
  let dimensions = $state<string | null>(null);

  function cappedNotice(limit: number): string {
    return t('response.body.truncated', { shown: formatSize(limit), total: formatSize(bytes.length) });
  }
</script>

{#if view === 'json' && json}
  {#if json.truncated}<p class="notice">{cappedNotice(CODE_VIEW_LIMIT)}</p>{/if}
  {#key view}<CodeView text={json.value} language="json" {schema} {deviations} {reveal} />{/key}
{:else if view === 'json' || view === 'text' || view === 'source'}
  {#if view === 'json'}<p class="notice">{t('response.body.invalidJson')}</p>{/if}
  {#if text.truncated}<p class="notice">{cappedNotice(CODE_VIEW_LIMIT)}</p>{/if}
  {#key view}<CodeView text={text.value} language="plain" wrap />{/key}
{:else if view === 'preview' && kind === 'html'}
  <iframe class="preview" sandbox="" title={t('response.body.previewTitle')} srcdoc={html}></iframe>
{:else if view === 'preview' && kind === 'xml'}
  {#if xml.truncated}<p class="notice">{cappedNotice(CODE_VIEW_LIMIT)}</p>{/if}
  {#key view}<CodeView text={xml.value} language="plain" />{/key}
{:else if view === 'preview' && kind === 'image'}
  <figure class="image rl-in">
    <img
      src={image}
      alt={t('response.body.imageAlt', { type })}
      onload={(event) => {
        const img = event.currentTarget as HTMLImageElement;
        dimensions = `${img.naturalWidth} × ${img.naturalHeight}`;
      }}
    />
    <figcaption>{type} · {formatSize(bytes.length)}{dimensions ? ` · ${dimensions}` : ''}</figcaption>
  </figure>
{:else if view === 'info'}
  <div class="info rl-in">
    <p>{t('response.body.binary', { type, size: formatSize(bytes.length) })}</p>
    <Actions actions={[{ label: t('response.body.viewHex'), run: () => onView('hex') }]} />
  </div>
{:else if view === 'hex'}
  {#if hex.truncated}<p class="notice">{cappedNotice(HEX_LIMIT)}</p>{/if}
  <pre class="code selectable rl-in">{hex.value}</pre>
{/if}

<style>
  .code {
    margin: 0;
    padding: 12px 16px;
    font-family: var(--font-code);
    font-size: var(--text-m);
    line-height: 20px;
    color: var(--text);
  }

  .notice {
    margin: 0;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .preview {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 240px;
    border: 0;
    /* Pages without a background would otherwise show the dark panel through. */
    background: #ffffff;
  }

  .image {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    padding: 12px 16px;
  }

  .image img {
    max-width: 100%;
    background: repeating-conic-gradient(var(--line) 0 25%, transparent 0 50%) 0 0 / 12px 12px;
  }

  figcaption,
  .info p {
    margin: 0;
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
  }
</style>

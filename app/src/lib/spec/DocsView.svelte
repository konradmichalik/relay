<script lang="ts">
  // The Docs tab (concept §7.4): what the spec says about the operation the request matches.
  // Descriptions are shown as plain text; Markdown from a spec is never rendered as HTML.
  import { t } from '../i18n';
  import type { OperationDocs, OperationRef, RequestSpecMatch, SpecEndpoint, SpecMediaType, SpecParameter } from '../ipc/spec-contract';
  import { methodColor } from '../response/status';
  import SchemaTree from './SchemaTree.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    match,
    docs,
    onChoose,
  }: {
    match: RequestSpecMatch;
    /** `null` while loading or for a match without one operation. */
    docs: OperationDocs | null;
    onChoose: (operation: OperationRef | null) => void;
  } = $props();

  const id = $props.id();
  const candidates = $derived(match.kind === 'ambiguous' ? match.candidates : match.kind === 'matched' && match.chosen ? match.candidates : []);
  const chosenValue = $derived(match.kind === 'matched' && match.chosen ? endpointKey(match.operation) : '');
  const groups = $derived.by(() => {
    const order: SpecParameter['in'][] = ['path', 'query', 'header', 'cookie'];
    return order.map((location) => ({ location, list: docs?.parameters.filter((p) => p.in === location) ?? [] })).filter((group) => group.list.length > 0);
  });

  function endpointKey(endpoint: SpecEndpoint): string {
    return `${endpoint.specId}\n${endpoint.method}\n${endpoint.path}`;
  }

  function choose(value: string): void {
    const picked = candidates.find((candidate) => endpointKey(candidate) === value);
    onChoose(picked ? { specId: picked.specId, method: picked.method, path: picked.path } : null);
  }

  const show = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value));
  const pretty = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value, null, 2));
</script>

{#snippet media(content: SpecMediaType[])}
  {#each content as item (item.mediaType)}
    <div class="media">
      <p class="media-type">
        <code>{item.mediaType}</code>{#if item.schemaName}<span class="schema-name">{item.schemaName}</span>{/if}
      </p>
      {#if item.schema}
        <SchemaTree schema={item.schema} root={item.schema} />
      {/if}
      {#each item.examples as example, index (index)}
        <details class="example">
          <summary>{example.name ? t('spec.docs.exampleNamed', { name: example.summary ?? example.name }) : t('spec.docs.example')}</summary>
          <pre class="selectable">{pretty(example.value)}</pre>
        </details>
      {/each}
    </div>
  {/each}
{/snippet}

<div class="docs">
  {#if candidates.length > 0}
    <div class="chooser">
      <label for="{id}-operation">
        {match.kind === 'ambiguous' ? t('spec.docs.ambiguous', { count: String(candidates.length) }) : t('spec.docs.chosen')}
      </label>
      <select id="{id}-operation" value={chosenValue} onchange={(event) => choose(event.currentTarget.value)}>
        <option value="">{t('spec.docs.choose')}</option>
        {#each candidates as candidate (endpointKey(candidate))}
          <option value={endpointKey(candidate)}>{candidate.method} {candidate.path}{candidate.summary ? ` · ${candidate.summary}` : ''} ({candidate.specId})</option>
        {/each}
      </select>
    </div>
  {/if}

  {#if match.kind === 'notInSpec'}
    <p class="note"><strong>{t('spec.notInSpec')}</strong> · {t('spec.docs.notInSpecHint')}</p>
    {#if match.methods.length > 0}
      <p class="note">{t('spec.docs.otherMethods', { methods: match.methods.join(', ') })}</p>
    {/if}
  {:else if match.kind === 'matched' && !docs}
    <p class="note">{t('spec.docs.loading')}</p>
  {/if}

  {#if docs && match.kind === 'matched'}
    <header>
      <h3>
        <span class="method" data-method={methodColor(docs.method)}>{docs.method}</span>
        <code class="path">{docs.path}</code>
      </h3>
      {#if docs.summary}<p class="summary">{docs.summary}</p>{/if}
      <p class="meta">
        {#if docs.deprecated}<span class="badge">{t('spec.deprecated')}</span>{/if}
        {#if docs.operationId}<code>{docs.operationId}</code>{/if}
        <span>{docs.specTitle ?? docs.specId}</span>
        {#if docs.location}
          <code class="location selectable" use:tooltip={t('spec.docs.locationHint')}>{docs.location.file}:{docs.location.line}</code>
        {/if}
      </p>
      {#if docs.description}<p class="description">{docs.description}</p>{/if}
    </header>

    {#if groups.length > 0}
      <section aria-labelledby="{id}-parameters">
        <h4 id="{id}-parameters">{t('spec.docs.parameters')}</h4>
        <!-- One under the other, not in columns: the response column is narrow. -->
        <ul class="params" aria-label={t('spec.docs.parameters')}>
          {#each groups as group (group.location)}
            {#each group.list as parameter (parameter.name)}
              <li>
                <div class="param-head">
                  <code class="param-name">{parameter.name}</code>
                  <span class="where">{group.location}</span>
                  <span class="flag" class:required={parameter.required}>{t(parameter.required ? 'spec.hover.required' : 'spec.hover.optional')}</span>
                  {#if parameter.deprecated}<span class="flag">{t('spec.deprecated')}</span>{/if}
                </div>
                {#if parameter.schema}<SchemaTree schema={parameter.schema} root={parameter.schema} />{/if}
                {#if parameter.description}<p class="description">{parameter.description}</p>{/if}
                {#if parameter.enum.length > 0}<p class="values">{t('spec.hover.values', { values: parameter.enum.map(show).join(', ') })}</p>{/if}
              </li>
            {/each}
          {/each}
        </ul>
      </section>
    {/if}

    {#if docs.requestBody}
      <section aria-labelledby="{id}-body">
        <h4 id="{id}-body">
          {t('spec.docs.requestBody')}
          <span class="flag" class:required={docs.requestBody.required}>{t(docs.requestBody.required ? 'spec.hover.required' : 'spec.hover.optional')}</span>
        </h4>
        {#if docs.requestBody.description}<p class="description">{docs.requestBody.description}</p>{/if}
        {@render media(docs.requestBody.content)}
      </section>
    {/if}

    {#if docs.responses.length > 0}
      <section aria-labelledby="{id}-responses">
        <h4 id="{id}-responses">{t('spec.docs.responses')}</h4>
        {#each docs.responses as response, index (response.status)}
          <details class="response" open={index === 0}>
            <summary><code class="status">{response.status}</code> {response.description ?? ''}</summary>
            {@render media(response.content)}
          </details>
        {/each}
      </section>
    {/if}
  {/if}
</div>

<style>
  .docs {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 14px 16px 24px;
    font-size: var(--text-m);
    color: var(--text);
  }

  header {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  h3 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0;
    font-size: var(--text-l);
    font-weight: 600;
    color: var(--ink);
  }

  /* The method as a badge in its colour, the same one the lists use. */
  .method {
    flex: 0 0 auto;
    padding: 1px 6px;
    border-radius: var(--radius-s);
    background: color-mix(in srgb, currentColor 12%, transparent);
    font-family: var(--font-code);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .path {
    font-family: var(--font-code);
    overflow-wrap: anywhere;
  }

  /* Every section starts the same way: a small heading on a rule, as the tables elsewhere. */
  h4 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0 0 8px;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-s);
    font-weight: 600;
    color: var(--muted);
  }

  p {
    margin: 0;
  }

  .summary {
    color: var(--ink);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: var(--text-s);
    color: var(--muted);
  }

  .meta code {
    font-family: var(--font-code);
  }

  .badge {
    padding: 0 5px;
    border: 1px solid var(--warn);
    border-radius: var(--radius-s);
    color: var(--warn-text);
  }

  .description {
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  .note {
    color: var(--muted);
  }

  .note strong {
    color: var(--text);
    font-weight: 600;
  }

  .chooser {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--raised);
  }

  .chooser label {
    font-weight: 500;
    color: var(--ink);
  }

  .chooser select {
    flex: 1 1 220px;
    min-width: 0;
    height: var(--control-height);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  .params {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .params li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 0;
    border-top: 1px solid var(--line);
  }

  .params li:first-child {
    border-top: 0;
    padding-top: 0;
  }

  .param-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
  }

  .param-name {
    color: var(--ink);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .where {
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    color: var(--muted);
    font-size: var(--text-s);
  }

  code {
    font-family: var(--font-code);
    font-size: var(--text-code);
  }

  .flag {
    font-size: var(--text-s);
    color: var(--muted);
  }

  .flag.required {
    font-weight: 600;
    color: var(--text);
  }

  .values {
    font-size: var(--text-s);
    color: var(--muted);
  }

  .media {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 6px 0 8px;
  }

  .media-type {
    display: flex;
    gap: 8px;
    font-size: var(--text-s);
    color: var(--muted);
  }

  .schema-name {
    font-weight: 600;
    color: var(--text);
  }

  .response {
    border-top: 1px solid var(--line);
    padding: 6px 0;
  }

  .response > summary,
  .example > summary {
    cursor: default;
  }

  .response > summary:focus-visible,
  .example > summary:focus-visible {
    outline: var(--focus-width) solid var(--action);
    outline-offset: 1px;
    border-radius: var(--radius-s);
  }

  .status {
    font-weight: 600;
    color: var(--ink);
  }

  pre {
    margin: 4px 0 0;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--raised);
    font-family: var(--font-code);
    font-size: var(--text-code);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .example > summary {
    font-size: var(--text-s);
    color: var(--muted);
  }
</style>

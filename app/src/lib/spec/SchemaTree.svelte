<script lang="ts">
  // One schema as a list of fields. Nested objects are collapsed (`<details>`, keyboard operable),
  // so a large schema stays readable; a component already open above is not expanded again,
  // which keeps recursive schemas finite.
  import { t } from '../i18n';
  import type { JsonSchema } from '../ipc/spec-contract';
  import SchemaTree from './SchemaTree.svelte';
  import { childSchema, deref, enumOf, objectShape, objectVariant, typeLabel } from './schema';

  let {
    schema,
    root,
    seen = [],
    depth = 0,
  }: {
    schema: JsonSchema;
    root: JsonSchema;
    /** Component names open on the way here. */
    seen?: string[];
    depth?: number;
  } = $props();

  const MAX_DEPTH = 8;

  /** An object, or an array of objects, whose fields can be listed below. */
  function nested(field: JsonSchema): JsonSchema | null {
    const object = objectVariant(field, root);
    if (object) return object;
    const items = childSchema(field, root, 0);
    return items ? objectVariant(items, root) : null;
  }

  const target = $derived(nested(schema));
  const shape = $derived(target ? objectShape(target, root) : null);
  const own = $derived(target ? deref(target, root).name : null);
  const lineage = $derived(own !== null && !seen.includes(own) ? [...seen, own] : seen);
  const fields = $derived(
    shape
      ? Object.entries(shape.properties).map(([name, field]) => {
          const resolved = deref(field, root);
          const inner = nested(field);
          const component = inner ? (deref(inner, root).name ?? null) : null;
          return {
            name,
            field,
            type: typeLabel(field, root),
            required: shape.required.includes(name),
            description: (field.description ?? resolved.schema.description ?? null) as string | null,
            values: enumOf(field, root),
            deprecated: field.deprecated === true || resolved.schema.deprecated === true,
            inner,
            repeated: component !== null && lineage.includes(component),
            component,
          };
        })
      : [],
  );
  const show = (value: unknown) => (typeof value === 'string' ? value : JSON.stringify(value));
</script>

{#if shape && fields.length > 0}
  <ul class="fields" class:root={depth === 0}>
    {#each fields as field (field.name)}
      <li>
        {#snippet line()}
          <code class="name">{field.name}</code>
          <code class="type">{field.type}</code>
          <span class="flag" class:required={field.required}>{t(field.required ? 'spec.hover.required' : 'spec.hover.optional')}</span>
          {#if field.deprecated}<span class="flag">{t('spec.deprecated')}</span>{/if}
        {/snippet}
        {#if field.inner && !field.repeated && depth < MAX_DEPTH}
          <details>
            <summary>{@render line()}</summary>
            {#if field.description}<p class="description">{field.description}</p>{/if}
            <SchemaTree schema={field.inner} {root} seen={field.component ? [...lineage, field.component] : lineage} depth={depth + 1} />
          </details>
        {:else}
          <div class="leaf">{@render line()}</div>
          {#if field.description}<p class="description">{field.description}</p>{/if}
          {#if field.repeated}<p class="note">{t('spec.docs.recursive', { schema: field.component ?? '' })}</p>{/if}
        {/if}
        {#if field.values.length > 0}
          <p class="values">{t('spec.hover.values', { values: field.values.map(show).join(', ') })}</p>
        {/if}
      </li>
    {/each}
  </ul>
{:else if depth === 0}
  <p class="plain"><code class="type">{typeLabel(schema, root)}</code></p>
{/if}

<style>
  .fields {
    margin: 0;
    padding: 0 0 0 14px;
    list-style: none;
    border-left: 1px solid var(--line);
  }

  .fields.root {
    padding-left: 0;
    border-left: 0;
  }

  li {
    padding: 3px 0;
  }

  .leaf,
  summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
  }

  summary {
    cursor: default;
    list-style-position: outside;
    margin-left: 12px;
  }

  summary:focus-visible {
    outline: var(--focus-width) solid var(--action);
    outline-offset: 1px;
    border-radius: var(--radius-s);
  }

  .leaf {
    padding-left: 12px;
  }

  .name {
    font-family: var(--font-code);
    font-size: var(--text-code);
    color: var(--ink);
  }

  .type {
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--text);
  }

  .flag {
    font-size: var(--text-s);
    color: var(--muted);
  }

  /* Required is a word plus weight, never colour alone. */
  .flag.required {
    font-weight: 600;
    color: var(--text);
  }

  .description,
  .values,
  .note,
  .plain {
    margin: 2px 0 0 12px;
    font-size: var(--text-s);
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .description {
    color: var(--text);
    white-space: pre-line;
  }

  .plain {
    margin-left: 0;
  }
</style>

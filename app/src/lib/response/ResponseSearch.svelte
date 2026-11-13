<script lang="ts">
  // The search field in the tab bar of the response (Signal boards): type to mark every hit in the
  // body, Enter and Shift+Enter step through them, Esc clears. The body is a CodeMirror view the
  // field reaches through `showHits`; ⌘F still opens CodeMirror's own panel.
  import { tick } from 'svelte';
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import { showHits } from './searchHits';

  /** Changes with the body shown, so the hits are marked again in the new text. */
  let { watch }: { watch: unknown } = $props();

  let query = $state('');
  let current = $state(0);
  let total = $state(0);

  function apply(next: number): void {
    const hits = showHits(query, next);
    total = hits.total;
    current = hits.current;
  }

  function step(direction: 1 | -1): void {
    if (total === 0) return;
    apply((current + direction + total) % total);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      step(event.shiftKey ? -1 : 1);
    } else if (event.key === 'Escape' && query !== '') {
      event.preventDefault();
      event.stopPropagation();
      query = '';
      apply(0);
    }
  }

  $effect(() => {
    void watch;
    if (query === '') return;
    void tick().then(() => apply(0));
  });
</script>

<label class="search">
  <Icon name="search" size={13} />
  <input
    type="search"
    aria-label={t('response.search.field')}
    placeholder={t('response.search.placeholder')}
    spellcheck="false"
    autocomplete="off"
    bind:value={query}
    oninput={() => apply(0)}
    onkeydown={onKey}
  />
  {#if query !== ''}
    <span class="count">{total === 0 ? t('response.search.none') : t('response.search.count', { current: String(current + 1), total: String(total) })}</span>
  {/if}
</label>

<style>
  .search {
    flex: 1 1 120px;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 104px;
    max-width: 200px;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--muted);
  }

  .search:focus-within {
    border-color: var(--action);
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .count {
    flex: 0 0 auto;
    font-size: var(--text-s);
    white-space: nowrap;
  }
</style>

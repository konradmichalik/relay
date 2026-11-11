<script lang="ts">
  // Workspace trust prompt (M2-15, concept §6.7 "Workspace not yet trusted"): non-blocking, so
  // sending keeps working; it lists what trust would unlock.
  import { t } from '../i18n';
  import type { TrustNeeds } from '../ipc/contract';

  let {
    needs,
    offered,
    busy,
    onTrust,
    onNotNow,
  }: {
    needs: TrustNeeds;
    /** A request just failed because of missing trust. */
    offered: boolean;
    busy: boolean;
    onTrust: () => void;
    onNotNow: () => void;
  } = $props();
</script>

<section class="banner rl-in" aria-labelledby="trust-title">
  <span class="square" aria-hidden="true"></span>
  <div class="text">
    <h2 id="trust-title">{t('trust.title')}</h2>
    <p>{offered ? `${t('trust.offered')} ${t('trust.hint')}` : t('trust.hint')}</p>
    <dl>
      {#if needs.envNames.length > 0}
        <dt>{t('trust.env')}</dt>
        <dd>
          {#each needs.envNames as name (name)}<code class="selectable">$env.{name}</code>{/each}
        </dd>
      {/if}
      {#if needs.outsidePaths.length > 0}
        <dt>{t('trust.paths')}</dt>
        <dd>
          {#each needs.outsidePaths as path (path)}<code class="selectable">{path}</code>{/each}
        </dd>
      {/if}
    </dl>
  </div>
  <div class="actions">
    <button type="button" class="primary" disabled={busy} onclick={onTrust}>{t('trust.trust')}</button>
    <button type="button" onclick={onNotNow}>{t('trust.notNow')}</button>
  </div>
</section>

<style>
  .banner {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    color: var(--text);
    font-size: var(--text-m);
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    margin-top: 5px;
    border-radius: 2px;
    background: var(--warn);
  }

  .text {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    color: var(--warn-text);
    font-size: var(--text-m);
    font-weight: 600;
  }

  p {
    margin: 2px 0 0;
  }

  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 4px 10px;
    margin: 6px 0 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    min-width: 0;
    margin: 0;
  }

  code {
    padding: 0 4px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-s);
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    flex: 0 0 auto;
    gap: 6px;
  }

  button {
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  button.primary {
    border-color: var(--action);
    background: var(--action);
    color: var(--on-action);
    font-weight: 600;
  }

  button:disabled {
    opacity: 0.6;
  }
</style>

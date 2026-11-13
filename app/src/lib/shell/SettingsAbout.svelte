<script lang="ts">
  // Settings › About (concept §6.9): version and build, the conformance baseline, the trust
  // commitments (canonical text in README.md) and the project links. The native "About relay"
  // menu item opens this section.
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '../i18n';
  import type { PageLink } from '../ipc/contract';
  import type { SettingsStore } from '../state/settings.svelte';
  import AppMark from './AppMark.svelte';

  let { settings }: { settings: SettingsStore } = $props();

  const COMMITMENTS = [1, 2, 3, 4, 5, 6].map((n) => ({
    title: `settings.about.trust.${n}.title` as MessageKey,
    body: `settings.about.trust.${n}.body` as MessageKey,
  }));
  const LINKS: [PageLink, MessageKey][] = [
    ['repository', 'settings.about.link.repository'],
    ['changelog', 'settings.about.link.changelog'],
    ['docs', 'settings.about.link.docs'],
    ['issues', 'settings.about.link.issues'],
  ];

  const info = $derived(settings.info);

  onMount(() => {
    void settings.loadInfo();
  });

  /** The webview must never navigate away; the app hands the page to the default browser. */
  function open(event: MouseEvent, link: PageLink): void {
    event.preventDefault();
    void settings.openLink(link);
  }
</script>

<div class="identity">
  <AppMark size={40} />
  <div class="titles">
    <p class="name">relay</p>
    {#if info}
      <p class="meta selectable">{t('settings.about.version', { version: info.version })} · {t('settings.about.build', { build: info.build })}</p>
    {/if}
  </div>
</div>

<section class="group" aria-labelledby="about-baseline">
  <h4 id="about-baseline">{t('settings.about.baseline.title')}</h4>
  {#if info}
    <p class="text">{t('settings.about.baseline', { version: info.conformanceBaseline })}</p>
  {/if}
</section>

<section class="group" aria-labelledby="about-trust">
  <h4 id="about-trust">{t('settings.about.trust')}</h4>
  <ol class="commitments">
    {#each COMMITMENTS as commitment (commitment.title)}
      <li><strong>{t(commitment.title)}</strong> {t(commitment.body)}</li>
    {/each}
  </ol>
</section>

<section class="group" aria-labelledby="about-links">
  <h4 id="about-links">{t('settings.about.links')}</h4>
  {#if info}
    <ul class="links">
      {#each LINKS as [link, label] (link)}
        <li><a href={info.links[link]} onclick={(event) => open(event, link)}>{t(label)}</a></li>
      {/each}
    </ul>
  {/if}
  {#if settings.linkError}
    <p class="error" role="alert">{t('settings.about.linkFailed')}: {settings.linkError}</p>
  {/if}
</section>

<section class="group" aria-labelledby="about-license">
  <h4 id="about-license">{t('settings.about.license.title')}</h4>
  {#if info}
    <p class="text"><a href={info.links.license} onclick={(event) => open(event, 'license')}>{t('settings.about.license')}</a></p>
  {/if}
</section>

<style>
  .identity {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .name {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  .meta {
    margin: 0;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  h4 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .text,
  .error {
    margin: 0;
    font-size: var(--text-m);
  }

  .text {
    color: var(--text);
  }

  .error {
    color: var(--risk-text);
  }

  .commitments,
  .links {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding-left: 18px;
    color: var(--text);
    font-size: var(--text-m);
  }

  .commitments strong {
    color: var(--ink);
    font-weight: 600;
  }

  .links {
    padding-left: 0;
    list-style: none;
  }

  /* The action colour misses 4.5:1 for text on dark surfaces; the underline marks the link. */
  a {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
</style>

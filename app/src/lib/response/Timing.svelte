<script lang="ts">
  import { t } from '../i18n';
  import type { MessageKey } from '../i18n';
  import type { Timings } from '../ipc/contract';
  import { formatDuration } from './format';

  let { timings, id }: { timings: Timings; id: string } = $props();

  const PHASES: { key: keyof Timings; label: MessageKey }[] = [
    { key: 'dnsMs', label: 'response.timing.dns' },
    { key: 'connectMs', label: 'response.timing.connect' },
    { key: 'tlsMs', label: 'response.timing.tls' },
    { key: 'firstByteMs', label: 'response.timing.firstByte' },
    { key: 'downloadMs', label: 'response.timing.download' },
  ];

  // A phase is `null` when it did not happen, e.g. no TLS for http:// or a reused connection.
  const phases = $derived(
    PHASES.flatMap(({ key, label }) => {
      const ms = timings[key];
      return ms === null ? [] : [{ key, label: t(label), ms }];
    }),
  );
  const sum = $derived(phases.reduce((total, phase) => total + phase.ms, 0) || 1);
</script>

<div class="timing rl-in" {id}>
  <div class="bars" aria-hidden="true">
    {#each phases as phase, index (phase.key)}
      <span class="bar {phase.key}" style:width="{(phase.ms / sum) * 100}%" style:animation-delay="{index * 60}ms"></span>
    {/each}
  </div>
  <ul class="labels">
    {#each phases as phase (phase.key)}
      <li class:wait={phase.key === 'firstByteMs'}>{phase.label} {formatDuration(phase.ms)}</li>
    {/each}
    <li class="total">{t('response.timing.total')} {formatDuration(timings.totalMs)}</li>
  </ul>
</div>

<style>
  .timing {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
  }

  .bars {
    display: flex;
    gap: 2px;
    height: 6px;
  }

  .bar {
    min-width: 2px;
    border-radius: 2px;
    background: var(--muted);
    transform-origin: left;
  }

  .bar.dnsMs {
    background: color-mix(in srgb, var(--muted) 35%, var(--line));
  }

  .bar.connectMs {
    background: color-mix(in srgb, var(--muted) 65%, var(--line));
  }

  .bar.firstByteMs {
    background: var(--ink);
  }

  .bar.downloadMs {
    background: var(--text);
  }

  .labels {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .wait,
  .total {
    color: var(--ink);
  }

  /* Concept §6.5: timing bars grow from the left, only when motion is welcome. */
  @media (prefers-reduced-motion: no-preference) {
    @keyframes grow {
      from {
        transform: scaleX(0);
      }
      to {
        transform: scaleX(1);
      }
    }

    .bar {
      animation: grow var(--duration-slow) var(--ease) both;
    }
  }
</style>

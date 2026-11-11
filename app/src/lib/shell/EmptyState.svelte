<script lang="ts">
  let { title, hint }: { title: string; hint: string } = $props();
</script>

<div class="empty">
  <p class="title">{title}</p>
  <p class="hint">{hint}</p>
</div>

<style>
  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 24px;
    text-align: center;
  }

  p {
    margin: 0;
    max-width: 280px;
  }

  .title {
    color: var(--ink);
    font-weight: 500;
  }

  .hint {
    color: var(--muted);
    font-size: var(--text-m);
  }
</style>

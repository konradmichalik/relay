<script lang="ts">
  // One entry of a TabMenu: the icon in front, the label as the name. The menu styles `[role="menuitem"]`.
  import type { Snippet } from 'svelte';
  import Icon from '../icons/Icon.svelte';
  import type { IconName } from '../icons/paths';

  let {
    icon,
    onclick,
    label = undefined,
    children,
  }: { icon: IconName; onclick: () => void; label?: string; children: Snippet } = $props();
</script>

<button type="button" role="menuitem" aria-label={label} {onclick}>
  <Icon name={icon} size={14} />
  {@render children()}
</button>

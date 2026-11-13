<script lang="ts">
  // A draggable, keyboard-operable divider. It reports pointer positions; the caller turns them
  // into a width or a split and clamps.
  let {
    orientation,
    label,
    value,
    min,
    max,
    onDrag,
    onStep,
    gap = false,
  }: {
    /** The gap between two cards: as wide as `--card-gap`, the line only shows on focus or drag. */
    gap?: boolean;
    /** `vertical` divides columns, `horizontal` divides rows. */
    orientation: 'vertical' | 'horizontal';
    label: string;
    value: number;
    min: number;
    max: number;
    onDrag: (clientX: number, clientY: number) => void;
    /** Arrow keys: -1 or +1 towards right/down. */
    onStep: (direction: -1 | 1) => void;
  } = $props();

  let dragging = $state(false);

  function down(event: PointerEvent): void {
    dragging = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function move(event: PointerEvent): void {
    if (dragging) {
      onDrag(event.clientX, event.clientY);
    }
  }

  function key(event: KeyboardEvent): void {
    const back = orientation === 'vertical' ? 'ArrowLeft' : 'ArrowUp';
    const forward = orientation === 'vertical' ? 'ArrowRight' : 'ArrowDown';
    if (event.key === back || event.key === forward) {
      event.preventDefault();
      onStep(event.key === back ? -1 : 1);
    }
  }
</script>

<!-- A focusable separator is the ARIA window-splitter pattern; Svelte counts separator as non-interactive. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="splitter"
  class:dragging
  class:gap
  data-orientation={orientation}
  role="separator"
  tabindex="0"
  aria-label={label}
  aria-orientation={orientation}
  aria-valuenow={Math.round(value)}
  aria-valuemin={min}
  aria-valuemax={max}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={() => (dragging = false)}
  onpointercancel={() => (dragging = false)}
  onkeydown={key}
></div>

<style>
  .splitter {
    position: relative;
    z-index: 5;
    flex: 0 0 auto;
    background: var(--line);
    touch-action: none;
  }

  /* A 1 px line with a wider invisible grab area. */
  .splitter::after {
    content: '';
    position: absolute;
  }

  [data-orientation='vertical'] {
    width: 1px;
    cursor: col-resize;
  }

  [data-orientation='vertical']::after {
    inset: 0 -3px;
  }

  [data-orientation='horizontal'] {
    height: 1px;
    cursor: row-resize;
  }

  [data-orientation='horizontal']::after {
    inset: -3px 0;
  }

  /* The 1 px line alone is too thin to show focus; the global ring goes around it as well. */
  .splitter:focus-visible,
  .splitter.dragging {
    background: var(--action);
  }

  .splitter.gap {
    background: transparent;
  }

  .splitter.gap[data-orientation='vertical'] {
    width: var(--card-gap);
  }

  .splitter.gap[data-orientation='horizontal'] {
    height: var(--card-gap);
  }

  .splitter.gap[data-orientation='vertical']:focus-visible,
  .splitter.gap[data-orientation='vertical'].dragging {
    background: linear-gradient(to right, transparent calc(50% - 1px), var(--action) calc(50% - 1px) calc(50% + 1px), transparent calc(50% + 1px));
  }

  .splitter.gap[data-orientation='horizontal']:focus-visible,
  .splitter.gap[data-orientation='horizontal'].dragging {
    background: linear-gradient(to bottom, transparent calc(50% - 1px), var(--action) calc(50% - 1px) calc(50% + 1px), transparent calc(50% + 1px));
  }
</style>

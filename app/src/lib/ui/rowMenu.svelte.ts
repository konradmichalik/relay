// The state of a context menu on the rows of a list: where it is open and for which row, and that
// focus returns to the row afterwards. Right click, the context menu key and ⇧F10 open it.

export class RowMenu<T> {
  menu = $state<(T & { x: number; y: number }) | null>(null);
  #trigger: HTMLElement | null = null;

  open(event: MouseEvent, target: T): void {
    event.preventDefault();
    this.#trigger = event.currentTarget as HTMLElement;
    this.menu = { ...target, x: event.clientX, y: event.clientY };
  }

  /** WebKit fires no `contextmenu` event for ⇧F10, so the keys open the menu themselves. */
  openFromKey(event: KeyboardEvent, target: T): void {
    if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return;
    event.preventDefault();
    this.#trigger = event.currentTarget as HTMLElement;
    const rect = this.#trigger.getBoundingClientRect();
    this.menu = { ...target, x: rect.left + 16, y: rect.bottom };
  }

  close = (): void => {
    this.menu = null;
    this.#trigger?.focus();
    this.#trigger = null;
  };

  /** Closes first, so the action finds focus where it left it; the target comes in as an argument because the menu state is gone by then. */
  pick = <U extends T>(target: U, action: (target: U) => void): void => {
    this.close();
    action(target);
  };
}

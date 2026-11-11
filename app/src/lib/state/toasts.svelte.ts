// Transient notices (concept §6.3 "External changes"): a toast only when the user has to decide
// something or loses nothing by missing it. Decision toasts stay until answered.

export interface ToastAction {
  label: string;
  primary?: boolean;
  run: () => void;
}

export interface Toast {
  id: number;
  tone: 'info' | 'warn';
  title: string;
  message?: string;
  actions: ToastAction[];
}

const INFO_TIMEOUT_MS = 6000;

export class Toasts {
  items = $state<Toast[]>([]);
  #next = 1;

  show(toast: Omit<Toast, 'id'>): number {
    const id = this.#next++;
    this.items = [...this.items, { ...toast, id }];
    if (toast.actions.length === 0) {
      setTimeout(() => this.dismiss(id), INFO_TIMEOUT_MS);
    }
    return id;
  }

  dismiss(id: number): void {
    this.items = this.items.filter((toast) => toast.id !== id);
  }

  /** Runs the action and closes its toast. */
  act(id: number, action: ToastAction): void {
    this.dismiss(id);
    action.run();
  }
}

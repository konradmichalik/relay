// Trust of the open folder: what it would unlock, the non-blocking prompt and revoke (settings).
import { t } from '../i18n';
import type { Ipc, TrustNeeds } from '../ipc/contract';
import { errorMessage } from './errors';
import type { Toasts } from './toasts.svelte';
import { isTrustError, showPrompt } from './trust';

export class TrustStore {
  needs = $state<TrustNeeds | null>(null);
  dismissed = $state(false);
  offered = $state(false);
  busy = $state(false);
  visible = $derived(showPrompt({ needs: this.needs, dismissed: this.dismissed, offered: this.offered }));

  #seq = 0;
  private readonly ipc: Ipc;
  private readonly toasts: Toasts;

  constructor(ipc: Ipc, toasts: Toasts) {
    this.ipc = ipc;
    this.toasts = toasts;
  }

  /** A newly opened folder starts without a decision. */
  async open(): Promise<void> {
    this.dismissed = false;
    this.offered = false;
    this.needs = null;
    await this.load();
  }

  async load(): Promise<void> {
    const seq = ++this.#seq;
    try {
      const needs = await this.ipc.trustNeeds();
      // An answer for a folder that was replaced meanwhile is dropped.
      if (seq === this.#seq) {
        this.needs = needs;
      }
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('trust.failed'), message: errorMessage(error), actions: [] });
    }
  }

  /** A result failed with a trust error: show the prompt again, even after "Not now". */
  offer(kind: string | null | undefined): void {
    if (!isTrustError(kind) || this.needs?.trusted) {
      return;
    }
    this.offered = true;
    this.dismissed = false;
    void this.load();
  }

  notNow(): void {
    this.dismissed = true;
    this.offered = false;
  }

  trust(): Promise<void> {
    return this.#set(true);
  }

  /** Revoking from settings does not prompt again right away; the next blocked request does. */
  async revoke(): Promise<void> {
    await this.#set(false);
    this.dismissed = true;
  }

  async #set(trusted: boolean): Promise<void> {
    this.busy = true;
    try {
      await this.ipc.setTrust(trusted);
      this.offered = false;
      await this.load();
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('trust.failed'), message: errorMessage(error), actions: [] });
    } finally {
      this.busy = false;
    }
  }
}

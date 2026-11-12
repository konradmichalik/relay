// The command line tool (M4-03, concept §6.9 Terminal and §14): install status, install and
// uninstall for the start window and Settings › Terminal, and the local ijhttp.
import { t, type MessageKey } from '../i18n';
import type { CliStatus, IjhttpInfo, Ipc } from '../ipc/contract';
import { errorMessage } from './errors';
import { isRecord } from './storage';

export interface TerminalMessage {
  tone: 'ok' | 'error';
  text: string;
}

/** Backend refusals with their own wording; anything else shows the backend message. */
const REFUSALS: Record<string, MessageKey> = {
  'cli.homebrew': 'cli.error.homebrew',
  'cli.conflict': 'cli.error.conflict',
  'cli.not_ours': 'cli.error.notOurs',
  'cli.cancelled': 'cli.error.cancelled',
  'cli.not_bundled': 'cli.error.notBundled',
  'cli.move_app': 'cli.error.moveApp',
};

export function refusalMessage(error: unknown, linkPath: string): string {
  const key = isRecord(error) && typeof error.kind === 'string' ? REFUSALS[error.kind] : undefined;
  return key ? t(key, { path: linkPath }) : errorMessage(error);
}

/**
 * The start window offers the install unless Homebrew or this app already provide `relay`, or a
 * foreign `relay` sits where the link would go (the backend refuses to replace it).
 */
export function offersInstall(status: CliStatus | null): boolean {
  if (status === null || !status.bundled) return false;
  switch (status.state) {
    case 'homebrew':
    case 'installed':
      return false;
    case 'other':
      return status.path !== status.linkPath;
    default:
      return true;
  }
}

export class TerminalStore {
  status = $state<CliStatus | null>(null);
  busy = $state(false);
  /** Result of the last install or uninstall, announced through a live region. */
  message = $state<TerminalMessage | null>(null);
  /** `undefined` until checked, then the path and version or `null` when none was found. */
  ijhttp = $state<IjhttpInfo | null | undefined>(undefined);
  offersInstall = $derived(offersInstall(this.status));

  private readonly ipc: Ipc;
  #ijhttpCheck: Promise<void> | null = null;

  constructor(ipc: Ipc) {
    this.ipc = ipc;
  }

  async load(): Promise<void> {
    try {
      this.status = await this.ipc.cliStatus();
    } catch (error) {
      this.message = { tone: 'error', text: errorMessage(error) };
    }
  }

  /** Runs `ijhttp --version` at most once per window; it can take seconds. */
  loadIjhttp(): Promise<void> {
    this.#ijhttpCheck ??= this.ipc.localIjhttp().then(
      (info) => {
        this.ijhttp = info;
      },
      () => {
        this.ijhttp = null;
      },
    );
    return this.#ijhttpCheck;
  }

  install(): Promise<void> {
    return this.#change(() => this.ipc.installCli(), 'cli.installed');
  }

  uninstall(): Promise<void> {
    return this.#change(() => this.ipc.uninstallCli(), 'cli.uninstalled');
  }

  async #change(action: () => Promise<CliStatus>, done: MessageKey): Promise<void> {
    this.busy = true;
    this.message = null;
    const linkPath = this.status?.linkPath ?? '/usr/local/bin/relay';
    try {
      this.status = await action();
      this.message = { tone: 'ok', text: t(done, { path: linkPath }) };
    } catch (error) {
      this.message = { tone: 'error', text: refusalMessage(error, linkPath) };
      await this.load();
    } finally {
      this.busy = false;
    }
  }
}

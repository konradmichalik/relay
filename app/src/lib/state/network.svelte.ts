// Settings › Network (concept §6.9): timeouts in seconds as typed, stored in milliseconds like the
// CLI flags, the redirect limit and the proxy. The native side validates again and refuses proxy
// credentials, so nothing secret reaches `app.json`.
import { t, type MessageKey } from '../i18n';
import type { Ipc, NetworkSettings, ProxyMode } from '../ipc/contract';
import { errorMessage } from './errors';
import { isRecord } from './storage';

export type NetworkField = 'connectTimeout' | 'readTimeout' | 'maxRedirects' | 'proxyUrl';

export interface NetworkError {
  /** The input the message belongs to; `null` for a problem with the whole form. */
  field: NetworkField | null;
  message: string;
}

const MAX_SECONDS = 24 * 60 * 60;
const MAX_REDIRECTS = 100;

const FIELD_OF_KIND: Record<string, NetworkField> = {
  'usage.invalid_connect_timeout': 'connectTimeout',
  'usage.invalid_read_timeout': 'readTimeout',
  'usage.invalid_max_redirects': 'maxRedirects',
  'usage.invalid_proxy': 'proxyUrl',
};

export class NetworkStore {
  /** Seconds as typed; `null` while the input is empty or not a number. */
  connectSeconds = $state<number | null>(60);
  readSeconds = $state<number | null>(60);
  maxRedirects = $state<number | null>(10);
  proxy = $state<ProxyMode>('environment');
  proxyUrl = $state('');
  noProxy = $state('');
  error = $state<NetworkError | null>(null);
  saving = $state(false);
  justSaved = $state(false);
  private saved = $state<NetworkSettings | null>(null);
  private readonly ipc: Ipc;

  constructor(ipc: Ipc) {
    this.ipc = ipc;
  }

  async load(): Promise<void> {
    try {
      this.show(await this.ipc.networkSettings());
      this.error = null;
    } catch (error) {
      this.error = { field: null, message: errorMessage(error) };
    }
  }

  /** Whether the form differs from what is stored. */
  get changed(): boolean {
    const draft = this.draft();
    return this.saved === null || draft === null || JSON.stringify(draft) !== JSON.stringify(this.saved);
  }

  edited(): void {
    this.justSaved = false;
    this.error = null;
  }

  async save(): Promise<boolean> {
    this.justSaved = false;
    this.error = this.check();
    const draft = this.draft();
    if (this.error !== null || draft === null) {
      return false;
    }
    this.saving = true;
    try {
      await this.ipc.saveNetworkSettings(draft);
      this.show(draft);
      this.justSaved = true;
      return true;
    } catch (error) {
      const kind = isRecord(error) && typeof error.kind === 'string' ? error.kind : '';
      this.error = { field: FIELD_OF_KIND[kind] ?? null, message: errorMessage(error) };
      return false;
    } finally {
      this.saving = false;
    }
  }

  private show(settings: NetworkSettings): void {
    this.saved = { ...settings };
    this.connectSeconds = settings.connectTimeoutMs / 1000;
    this.readSeconds = settings.readTimeoutMs / 1000;
    this.maxRedirects = settings.maxRedirects;
    this.proxy = settings.proxy;
    this.proxyUrl = settings.proxyUrl;
    this.noProxy = settings.noProxy;
  }

  /** The first problem the form shows before asking the native side, in field order. */
  private check(): NetworkError | null {
    const invalid = (field: NetworkField, key: MessageKey): NetworkError => ({ field, message: t(key) });
    if (!validSeconds(this.connectSeconds)) {
      return invalid('connectTimeout', 'settings.network.timeout.invalid');
    }
    if (!validSeconds(this.readSeconds)) {
      return invalid('readTimeout', 'settings.network.timeout.invalid');
    }
    const redirects = this.maxRedirects;
    if (redirects === null || !Number.isInteger(redirects) || redirects < 0 || redirects > MAX_REDIRECTS) {
      return invalid('maxRedirects', 'settings.network.redirects.invalid');
    }
    const url = this.proxyUrl.trim();
    // The URL is stored in every mode, so its credentials would be too.
    if (hasCredentials(url)) {
      return invalid('proxyUrl', 'settings.network.proxyUrl.credentials');
    }
    if (this.proxy === 'manual' && url === '') {
      return invalid('proxyUrl', 'settings.network.proxyUrl.empty');
    }
    return null;
  }

  private draft(): NetworkSettings | null {
    const { connectSeconds, readSeconds, maxRedirects } = this;
    if (connectSeconds === null || readSeconds === null || maxRedirects === null) {
      return null;
    }
    return {
      connectTimeoutMs: Math.round(connectSeconds * 1000),
      readTimeoutMs: Math.round(readSeconds * 1000),
      maxRedirects,
      proxy: this.proxy,
      proxyUrl: this.proxyUrl.trim(),
      noProxy: this.noProxy.trim(),
    };
  }
}

function validSeconds(seconds: number | null): boolean {
  return seconds !== null && Number.isFinite(seconds) && Math.round(seconds * 1000) >= 1 && seconds <= MAX_SECONDS;
}

/** `user[:password]@` before the host. */
function hasCredentials(url: string): boolean {
  const authority = url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, '').split(/[/?#]/)[0];
  return authority.includes('@');
}

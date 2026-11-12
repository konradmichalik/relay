import type { MessageKey } from '../i18n';
import type { TransportPhase } from '../ipc/contract';

export type Tone = 'ok' | 'warn' | 'risk' | 'neutral';
export type MethodColor = 'get' | 'post' | 'put' | 'patch' | 'delete' | 'other';

const REASONS: Record<number, string> = {
  100: 'Continue',
  101: 'Switching Protocols',
  200: 'OK',
  201: 'Created',
  202: 'Accepted',
  204: 'No Content',
  206: 'Partial Content',
  301: 'Moved Permanently',
  302: 'Found',
  303: 'See Other',
  304: 'Not Modified',
  307: 'Temporary Redirect',
  308: 'Permanent Redirect',
  400: 'Bad Request',
  401: 'Unauthorized',
  403: 'Forbidden',
  404: 'Not Found',
  405: 'Method Not Allowed',
  409: 'Conflict',
  410: 'Gone',
  415: 'Unsupported Media Type',
  422: 'Unprocessable Content',
  429: 'Too Many Requests',
  500: 'Internal Server Error',
  501: 'Not Implemented',
  502: 'Bad Gateway',
  503: 'Service Unavailable',
  504: 'Gateway Timeout',
};

/** `200 OK`; reason phrases are protocol text, not UI strings, so they are not translated. */
export function statusLine(status: number): string {
  const reason = REASONS[status];
  return reason ? `${status} ${reason}` : String(status);
}

/** Concept §6.4: 2xx ok, 3xx warn, 4xx and 5xx risk. */
export function statusTone(status: number): Tone {
  if (status >= 200 && status < 300) {
    return 'ok';
  }
  if (status >= 300 && status < 400) {
    return 'warn';
  }
  return status >= 400 ? 'risk' : 'neutral';
}

const METHOD_COLORS: readonly string[] = ['get', 'post', 'put', 'patch', 'delete'];

/**
 * The `--method-*` colour of a method, used wherever a method is shown (`data-method` in base.css).
 * One colour per method is an owner decision over concept §6.4's three tiers (docs/implementation.md §13).
 */
export function methodColor(method: string): MethodColor {
  const lower = method.toLowerCase();
  return METHOD_COLORS.includes(lower) ? (lower as MethodColor) : 'other';
}

export interface ErrorLook {
  title: MessageKey;
  /** Explanation under the status row, `{host}` is filled from the request URL. */
  hint: MessageKey | null;
  /** Script errors keep the response; transport errors replace it. */
  scope: 'transport' | 'script' | 'request';
}

const TRANSPORT: Record<string, Omit<ErrorLook, 'scope'>> = {
  'transport.refused': { title: 'response.error.refused', hint: 'response.error.refused.hint' },
  'transport.dns': { title: 'response.error.dns', hint: 'response.error.dns.hint' },
  'transport.timeout': { title: 'response.error.timeout', hint: 'response.error.timeout.hint' },
  'transport.tls_untrusted': { title: 'response.error.tlsUntrusted', hint: 'response.error.tlsUntrusted.hint' },
  'transport.tls': { title: 'response.error.tls', hint: 'response.error.tls.hint' },
  'transport.too_many_redirects': { title: 'response.error.redirects', hint: 'response.error.redirects.hint' },
  'transport.insecure_redirect': { title: 'response.error.insecureRedirect', hint: null },
  'transport.body_too_large': { title: 'response.error.bodyTooLarge', hint: null },
  'transport.proxy': { title: 'response.error.proxy', hint: null },
};

/** A stopped DDEV or OrbStack project is the usual cause on local hosts, so only they get that hint. */
const LOCAL_HINTS: Record<string, MessageKey> = {
  'transport.refused': 'response.error.refused.localHint',
  'transport.dns': 'response.error.dns.localHint',
};

const TIMEOUT_TITLES: Record<TransportPhase, MessageKey> = {
  dns: 'response.error.timeout.dns',
  connect: 'response.error.timeout.connect',
  tls: 'response.error.timeout.tls',
  first_byte: 'response.error.timeout.firstByte',
  download: 'response.error.timeout.download',
};

const PHASE_LABELS: Record<TransportPhase, MessageKey> = {
  dns: 'response.phase.dns',
  connect: 'response.phase.connect',
  tls: 'response.phase.tls',
  first_byte: 'response.phase.firstByte',
  download: 'response.phase.download',
};

/** Label of the sending row; before the first phase event it says "Waiting for response". */
export function phaseLabel(phase: TransportPhase | null): MessageKey {
  return phase ? PHASE_LABELS[phase] : 'response.sending';
}

/**
 * Look of `result.error`; kinds from `crates/relay-core/src/engine/error.rs` and `script/mod.rs`.
 * `url` is the request URL, it picks the hint for local hosts.
 */
export function errorLook(error: { kind: string; phase?: TransportPhase }, url = ''): ErrorLook {
  const { kind } = error;
  const transport = TRANSPORT[kind];
  if (transport) {
    const title = kind === 'transport.timeout' && error.phase ? TIMEOUT_TITLES[error.phase] : transport.title;
    const local = LOCAL_HINTS[kind] && isLocalHost(hostnameOf(url)) ? LOCAL_HINTS[kind] : null;
    return { title, hint: local ?? transport.hint, scope: 'transport' };
  }
  if (kind.startsWith('transport.')) {
    return { title: 'response.error.transport', hint: null, scope: 'transport' };
  }
  if (kind === 'script.timeout') {
    return { title: 'response.error.scriptTimeout', hint: 'response.error.script.hint', scope: 'script' };
  }
  if (kind.startsWith('script.')) {
    return { title: 'response.error.script', hint: 'response.error.script.hint', scope: 'script' };
  }
  return { title: 'response.error.notSent', hint: null, scope: 'request' };
}

// `.local` covers `*.orb.local`.
const LOCAL_SUFFIXES = ['.localhost', '.test', '.local', '.ddev.site'];

/** Loopback and the development domains of DDEV, OrbStack and friends; `hostname` as `URL.hostname` gives it. */
export function isLocalHost(hostname: string): boolean {
  const host = hostname.toLowerCase().replace(/\.$/, '');
  if (host === 'localhost' || host === '[::1]' || host === '::1' || /^127(\.\d{1,3}){3}$/.test(host)) {
    return true;
  }
  return LOCAL_SUFFIXES.some((suffix) => host.endsWith(suffix));
}

function hostnameOf(url: string): string {
  try {
    return new URL(url).hostname;
  } catch {
    return '';
  }
}

export function hostOf(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

import type { MessageKey } from '../i18n';

export type Tone = 'ok' | 'warn' | 'risk' | 'neutral';
export type MethodTier = 'read' | 'write' | 'destroy';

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

/** Concept §6.4: methods in three tiers by effect, not one colour per method. */
export function methodTier(method: string): MethodTier {
  const upper = method.toUpperCase();
  if (upper === 'DELETE') {
    return 'destroy';
  }
  return ['POST', 'PUT', 'PATCH'].includes(upper) ? 'write' : 'read';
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
  'transport.tls': { title: 'response.error.tls', hint: null },
  'transport.too_many_redirects': { title: 'response.error.redirects', hint: 'response.error.redirects.hint' },
  'transport.insecure_redirect': { title: 'response.error.insecureRedirect', hint: null },
  'transport.body_too_large': { title: 'response.error.bodyTooLarge', hint: null },
  'transport.proxy': { title: 'response.error.proxy', hint: null },
};

/** Look of `result.error.kind`; kinds from `crates/relay-core/src/engine/error.rs` and `script/mod.rs`. */
export function errorLook(kind: string): ErrorLook {
  const transport = TRANSPORT[kind];
  if (transport) {
    return { ...transport, scope: 'transport' };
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

export function hostOf(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

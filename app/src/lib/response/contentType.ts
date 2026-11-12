// Picks how a response body is shown (concept §6.3): detected from `Content-Type`, switchable.

export type BodyKind = 'json' | 'html' | 'xml' | 'image' | 'text' | 'binary' | 'empty';
export type BodyView = 'json' | 'text' | 'source' | 'preview' | 'info' | 'hex';

export function headerValue(headers: readonly [string, string][], name: string): string | null {
  const wanted = name.toLowerCase();
  return headers.find(([key]) => key.toLowerCase() === wanted)?.[1] ?? null;
}

/** The media type without parameters, lower-cased: `application/json; charset=utf-8` → `application/json`. */
export function mediaType(contentType: string | null): string {
  return (contentType ?? '').split(';')[0].trim().toLowerCase();
}

const TEXT_TYPES = new Set([
  'application/javascript',
  'application/x-www-form-urlencoded',
  'application/x-ndjson',
  'application/graphql',
  'application/yaml',
  'application/x-yaml',
  'application/sql',
  'application/csv',
]);

/** A missing or generic type falls back to sniffing: printable UTF-8 is text, anything else binary. */
export function looksLikeText(bytes: Uint8Array): boolean {
  const sample = bytes.subarray(0, 4096);
  if (sample.includes(0)) {
    return false;
  }
  try {
    // A multi-byte sequence cut at the sample end is fine; `stream` keeps it pending instead of failing.
    new TextDecoder('utf-8', { fatal: true }).decode(sample, { stream: true });
    return true;
  } catch {
    return false;
  }
}

export function bodyKind(contentType: string | null, bytes: Uint8Array): BodyKind {
  if (bytes.length === 0) {
    return 'empty';
  }
  const type = mediaType(contentType);
  if (type === 'application/json' || type === 'text/json' || type.endsWith('+json')) {
    return 'json';
  }
  if (type === 'text/html' || type === 'application/xhtml+xml') {
    return 'html';
  }
  if (type.startsWith('image/')) {
    return 'image';
  }
  if (type === 'application/xml' || type === 'text/xml' || type.endsWith('+xml')) {
    return 'xml';
  }
  if (type.startsWith('text/') || TEXT_TYPES.has(type)) {
    return 'text';
  }
  return looksLikeText(bytes) ? 'text' : 'binary';
}

/** Views offered by the switcher, the first one is the default. */
export function viewsFor(kind: BodyKind): BodyView[] {
  switch (kind) {
    case 'json':
      return ['json', 'text', 'hex'];
    case 'html':
    case 'xml':
      return ['source', 'preview', 'hex'];
    case 'image':
      return ['preview', 'hex'];
    case 'text':
      return ['text', 'hex'];
    case 'binary':
      return ['info', 'hex'];
    case 'empty':
      return [];
  }
}

const EXTENSIONS: Record<string, string> = {
  'application/json': 'json',
  'application/pdf': 'pdf',
  'application/zip': 'zip',
  'application/javascript': 'js',
  'application/xml': 'xml',
  'application/xhtml+xml': 'html',
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/gif': 'gif',
  'image/webp': 'webp',
  'image/svg+xml': 'svg',
  'text/html': 'html',
  'text/csv': 'csv',
  'text/xml': 'xml',
  'text/plain': 'txt',
};

function extensionFor(contentType: string | null): string {
  const type = mediaType(contentType);
  if (EXTENSIONS[type]) {
    return EXTENSIONS[type];
  }
  if (type.endsWith('+json')) {
    return 'json';
  }
  if (type.endsWith('+xml')) {
    return 'xml';
  }
  return type.startsWith('text/') ? 'txt' : 'bin';
}

function lastSegment(url: string): string {
  try {
    const segment = new URL(url).pathname.split('/').filter(Boolean).pop() ?? '';
    return decodeURIComponent(segment);
  } catch {
    return '';
  }
}

/** Name offered in the save dialog: the URL's last path segment, `response` without one, plus an extension from the type. */
export function suggestedFileName(url: string, contentType: string | null): string {
  const name = lastSegment(url).replace(/[/\\:]/g, '_').replace(/^\.+/, '');
  if (/\.[a-z0-9]{1,5}$/i.test(name)) {
    return name;
  }
  return `${name || 'response'}.${extensionFor(contentType)}`;
}

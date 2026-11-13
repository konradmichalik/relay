// Production guard (concept §6.3, M2-07): writing requests in a production environment need a
// single deliberate keystroke, ⇧⌘↵. The send shortcut pressed twice out of habit must not pass.

export const PRODUCTION_CONFIRMATION_KIND = 'usage.production_confirmation_required';

// The same list as `SAFE_METHODS` in `runner/production.rs`: every other method, a custom or WebDAV
// verb included, may change state.
const SAFE_METHODS = new Set(['GET', 'HEAD', 'OPTIONS', 'TRACE']);

export function isWritingMethod(method: string): boolean {
  return !SAFE_METHODS.has(method.toUpperCase());
}

export function needsConfirmation(method: string, production: boolean): boolean {
  return production && isWritingMethod(method);
}

export interface KeyLike {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

export type GuardKeyAction = 'confirm' | 'cancel' | 'swallow' | 'pass';

/** What a key press does while the confirmation is shown. */
export function guardKeyAction(event: KeyLike): GuardKeyAction {
  if (event.key === 'Escape') {
    return 'cancel';
  }
  if (event.key !== 'Enter') {
    return 'pass';
  }
  const command = event.metaKey || event.ctrlKey;
  if (command && event.shiftKey && !event.altKey) {
    return 'confirm';
  }
  // Plain ↵, ⌘↵ and every other Enter combination are ignored, including on a focused button.
  return 'swallow';
}

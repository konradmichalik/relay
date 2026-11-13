// Webview shortcuts. Inside Tauri the native menu owns the accelerators of `commands.ts` and the
// webview never sees those keys, so they are mapped here only outside Tauri (dev server), which
// keeps every command from firing twice. Shortcuts without a menu item are always mapped.
import type { CommandId } from '../commands';

export interface ShortcutEvent {
  key: string;
  /** Physical key; letters are matched by code because ⌥ changes `key` on macOS. */
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

export type Shortcut = { kind: 'command'; id: CommandId } | { kind: 'tab'; digit: number };

interface MenuShortcut {
  code: string;
  shift: boolean;
  alt: boolean;
  id: CommandId;
}

// Mirrors the accelerators in `src-tauri/src/menu.rs`.
export const MENU_SHORTCUTS: readonly MenuShortcut[] = [
  { code: 'Comma', shift: false, alt: false, id: 'app.settings' },
  { code: 'KeyO', shift: false, alt: false, id: 'file.openFolder' },
  { code: 'KeyI', shift: true, alt: false, id: 'file.import' },
  { code: 'KeyN', shift: false, alt: false, id: 'file.newRequest' },
  { code: 'KeyS', shift: false, alt: false, id: 'file.save' },
  { code: 'KeyW', shift: false, alt: false, id: 'file.closeTab' },
  { code: 'KeyT', shift: true, alt: false, id: 'file.reopenClosedTab' },
  { code: 'KeyF', shift: true, alt: false, id: 'edit.findInResponse' },
  { code: 'KeyB', shift: false, alt: false, id: 'view.toggleSidebar' },
  { code: 'KeyR', shift: false, alt: true, id: 'view.toggleResponse' },
  { code: 'KeyK', shift: false, alt: false, id: 'view.jumpTo' },
  { code: 'KeyA', shift: true, alt: false, id: 'view.allTabs' },
  { code: 'KeyE', shift: true, alt: false, id: 'view.variables' },
  { code: 'KeyF', shift: false, alt: true, id: 'view.toggleForm' },
  { code: 'Enter', shift: false, alt: false, id: 'run.send' },
  { code: 'KeyR', shift: true, alt: false, id: 'run.testFile' },
  { code: 'Period', shift: false, alt: false, id: 'run.cancel' },
  { code: 'KeyE', shift: false, alt: false, id: 'run.switchEnvironment' },
];

export function shortcutFor(event: ShortcutEvent, nativeMenu: boolean): Shortcut | null {
  if (!(event.metaKey || event.ctrlKey)) {
    return null;
  }
  const { code, shiftKey: shift, altKey: alt } = event;
  // ⌘1 to ⌘9 have no menu item: macOS menus do not list one entry per tab.
  const digit = /^Digit([1-9])$/.exec(code);
  if (digit && !shift && !alt) {
    return { kind: 'tab', digit: Number(digit[1]) };
  }
  if (nativeMenu) {
    return null;
  }
  const match = MENU_SHORTCUTS.find((s) => s.code === code && s.shift === shift && s.alt === alt);
  return match ? { kind: 'command', id: match.id } : null;
}

const KEY_GLYPHS: Record<string, string> = { Enter: '↵', Comma: ',', Period: '.' };

/** The menu accelerator of `id` as macOS prints it (`⌥⇧⌘` order), or `null` without one. */
export function shortcutLabel(id: CommandId): string | null {
  const shortcut = MENU_SHORTCUTS.find((s) => s.id === id);
  if (!shortcut) {
    return null;
  }
  const key = KEY_GLYPHS[shortcut.code] ?? shortcut.code.replace(/^Key/, '');
  return `${shortcut.alt ? '⌥' : ''}${shortcut.shift ? '⇧' : ''}⌘${key}`;
}

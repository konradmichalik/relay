/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { Check, HttpFile, RequestResult } from '../ipc/contract';
import { environmentTone, reconcileEnvironment } from './environment';
import { buildTree, externalAction, requestPath } from './files';
import { clearFiles, fileGlyph, recordResult } from './glyphs';
import { guardKeyAction, isWritingMethod, needsConfirmation } from './guard';
import { requestId } from './history';
import { MENU_SHORTCUTS, shortcutFor, shortcutLabel, type ShortcutEvent } from './keys';
import { CARD_GAP, clampResponse, isNarrow } from './layout';

const key = (k: string, mods: Partial<ShortcutEvent> = {}): ShortcutEvent => ({
  key: k,
  code: k === 'Enter' ? 'Enter' : `Key${k.toUpperCase()}`,
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
});

describe('production guard keys', () => {
  it('confirms only with ⇧⌘↵', () => {
    expect(guardKeyAction(key('Enter', { metaKey: true, shiftKey: true }))).toBe('confirm');
  });

  it('swallows plain ↵ and ⌘↵', () => {
    expect(guardKeyAction(key('Enter'))).toBe('swallow');
    expect(guardKeyAction(key('Enter', { metaKey: true }))).toBe('swallow');
    expect(guardKeyAction(key('Enter', { metaKey: true, shiftKey: true, altKey: true }))).toBe('swallow');
  });

  it('cancels with ⎋ and lets other keys pass', () => {
    expect(guardKeyAction(key('Escape'))).toBe('cancel');
    expect(guardKeyAction(key('a'))).toBe('pass');
  });

  it('asks only for writing methods in production', () => {
    expect(['POST', 'put', 'PATCH', 'DELETE'].every(isWritingMethod)).toBe(true);
    expect(needsConfirmation('GET', true)).toBe(false);
    expect(needsConfirmation('DELETE', false)).toBe(false);
    expect(needsConfirmation('DELETE', true)).toBe(true);
  });

  it('asks for every method that is not known to be safe, as the core does', () => {
    for (const method of ['PURGE', 'move', 'LOCK', 'MKCOL', 'FOO']) expect(isWritingMethod(method), method).toBe(true);
    for (const method of ['GET', 'head', 'OPTIONS', 'trace']) expect(isWritingMethod(method), method).toBe(false);
    expect(needsConfirmation('PURGE', true)).toBe(true);
  });
});

describe('environment colour', () => {
  it('maps none, local, staging-like and production', () => {
    expect(environmentTone(null)).toBe('none');
    expect(environmentTone({ name: 'local', production: false })).toBe('neutral');
    expect(environmentTone({ name: 'staging', production: false })).toBe('warn');
    expect(environmentTone({ name: 'stage-eu', production: false })).toBe('warn');
    expect(environmentTone({ name: 'stagecoach', production: false })).toBe('neutral');
    expect(environmentTone({ name: 'live', production: true })).toBe('risk');
  });

  it('falls back to no environment when the selected one disappears', () => {
    const envs = [{ name: 'local', production: false }];
    expect(reconcileEnvironment('local', envs)).toBe('local');
    expect(reconcileEnvironment('staging', envs)).toBeNull();
  });
});

const check = (status: Check['status']): Check => ({ name: 'c', status, message: null, line: null });
const result = (id: string, file: string, checks: Check[], error: RequestResult['error'] = null): RequestResult => ({
  id,
  file,
  line: 1,
  name: null,
  request: null,
  response: null,
  checks,
  globalsSet: [],
  warnings: [],
  error,
});

describe('last-run glyph', () => {
  it('keeps the backend value until something ran', () => {
    expect(fileGlyph(new Map(), 'a.http', 'notRun')).toBe('notRun');
  });

  it('is ✕ when any latest result failed, ✓ when all passed', () => {
    let results = recordResult(new Map(), result('a.http#1', 'a.http', [check('passed')]));
    expect(fileGlyph(results, 'a.http', 'notRun')).toBe('passed');
    results = recordResult(results, result('a.http#2', 'a.http', [check('failed')]));
    expect(fileGlyph(results, 'a.http', 'notRun')).toBe('failed');
    results = recordResult(results, result('a.http#2', 'a.http', [check('passed'), check('skipped')]));
    expect(fileGlyph(results, 'a.http', 'notRun')).toBe('passed');
  });

  it('counts errors as failures and starts over for a file run', () => {
    const error = { kind: 'transport.refused', message: 'refused' };
    let results = recordResult(new Map(), result('a.http#1', 'a.http', [], error));
    expect(fileGlyph(results, 'a.http', 'notRun')).toBe('failed');
    results = clearFiles(results, ['a.http']);
    expect(fileGlyph(results, 'a.http', 'passed')).toBe('passed');
  });
});

describe('external changes', () => {
  it('reloads silently and asks only on conflict', () => {
    expect(externalAction('unchanged')).toBe('none');
    expect(externalAction('reloadSilently')).toBe('reload');
    expect(externalAction('conflict')).toBe('conflict');
  });
});

describe('sidebar tree', () => {
  const file = (relative: string): HttpFile => ({
    path: `/w/${relative}`,
    relative,
    readOnly: false,
    outsideRoot: false,
    requestCount: 1,
    lastRun: 'notRun',
  });

  it('groups by folder, folders first', () => {
    const tree = buildTree([file('z.http'), file('api/b.http'), file('api/a.http')]);
    expect(tree.children.map((n) => n.name)).toEqual(['api', 'z.http']);
    const api = tree.children[0];
    expect(api.kind === 'folder' && api.children.map((n) => n.name)).toEqual(['a.http', 'b.http']);
  });
});

describe('layout', () => {
  it('switches to the narrow layout below 1100 px', () => {
    expect(isNarrow(1099)).toBe(true);
    expect(isNarrow(1100)).toBe(false);
  });

  it('leaves the editor its minimum, the three card gaps and the editor card border', () => {
    expect(clampResponse(900, 1200, 224)).toBe(1200 - 224 - 480 - 3 * CARD_GAP - 2);
    expect(clampResponse(100, 1200, 224)).toBe(360);
  });
});

describe('request ids', () => {
  it('joins names and positions like the report', () => {
    expect(requestId('api/books.http', 'List books')).toBe('api/books.http#List books');
    expect(requestId('api/books.http', '#3')).toBe('api/books.http#3');
  });
});

describe('webview shortcuts', () => {
  it('maps menu shortcuts only without the native menu', () => {
    const toggle = key('b', { metaKey: true });
    expect(shortcutFor(toggle, false)).toEqual({ kind: 'command', id: 'view.toggleSidebar' });
    expect(shortcutFor(toggle, true)).toBeNull();
  });

  it('tells ⌘⌥R from ⌘⇧R by code', () => {
    expect(shortcutFor(key('®', { code: 'KeyR', metaKey: true, altKey: true }), false)).toEqual({ kind: 'command', id: 'view.toggleResponse' });
    expect(shortcutFor(key('r', { metaKey: true, shiftKey: true }), false)).toEqual({ kind: 'command', id: 'run.testFile' });
  });

  it('always maps tab digits, which have no menu item', () => {
    expect(shortcutFor({ ...key('3', { metaKey: true }), code: 'Digit3' }, true)).toEqual({ kind: 'tab', digit: 3 });
    expect(shortcutFor(key('s'), true)).toBeNull();
  });

  it('maps ⌘K to the command palette', () => {
    expect(shortcutFor(key('k', { metaKey: true }), false)).toEqual({ kind: 'command', id: 'view.jumpTo' });
  });

  it('prints menu shortcuts in macOS order for the palette', () => {
    expect(shortcutLabel('run.testFile')).toBe('⇧⌘R');
    expect(shortcutLabel('view.toggleResponse')).toBe('⌥⌘R');
    expect(shortcutLabel('run.send')).toBe('⌘↵');
    expect(shortcutLabel('app.settings')).toBe('⌘,');
    expect(shortcutLabel('file.import')).toBe('⇧⌘I');
    expect(shortcutLabel('file.newRequest')).toBe('⌘N');
    expect(shortcutLabel('run.cancel')).toBe('⌘.');
    for (const { id } of MENU_SHORTCUTS) {
      expect(shortcutLabel(id), id).toMatch(/^⌥?⇧?⌘.$/u);
    }
    expect(shortcutLabel('help.docs')).toBeNull();
  });

  it('leaves save, the tab list, import, cancel and find to the native menu', () => {
    const cases: [ShortcutEvent, string][] = [
      [key('s', { metaKey: true }), 'file.save'],
      [key('n', { code: 'KeyN', metaKey: true }), 'file.newRequest'],
      [key('a', { metaKey: true, shiftKey: true }), 'view.allTabs'],
      [key('I', { code: 'KeyI', metaKey: true, shiftKey: true }), 'file.import'],
      [key('.', { code: 'Period', metaKey: true }), 'run.cancel'],
      [key('F', { code: 'KeyF', metaKey: true, shiftKey: true }), 'edit.findInResponse'],
    ];
    for (const [event, id] of cases) {
      expect(shortcutFor(event, false), id).toEqual({ kind: 'command', id });
      expect(shortcutFor(event, true), id).toBeNull();
    }
  });

  it('keeps ⌘I for the variable under the cursor and ⌘F for the focused view', () => {
    expect(shortcutFor(key('i', { metaKey: true }), false)).toBeNull();
    expect(shortcutFor(key('f', { metaKey: true }), false)).toBeNull();
  });

  it('mirrors every accelerator of menu.rs', () => {
    expect(menuAccelerators()).toEqual(
      MENU_SHORTCUTS.map(({ id, code, shift, alt }) => ({ id, code, shift, alt })).sort((a, b) => a.id.localeCompare(b.id)),
    );
  });
});

const MENU_RS = readFileSync(new URL('../../../src-tauri/src/menu.rs', import.meta.url), 'utf8');
const KEY_CODES: Record<string, string> = { ',': 'Comma', '.': 'Period', Enter: 'Enter' };

/** `command(app, catalog, "id", Some("CmdOrCtrl+…"))` items of the native menu as shortcuts. */
function menuAccelerators(): { id: string; code: string; shift: boolean; alt: boolean }[] {
  return [...MENU_RS.matchAll(/command\(\s*app,\s*catalog,\s*"([\w.]+)",\s*Some\("([^"]+)"\)/g)]
    .map(([, id, accelerator]) => {
      const parts = accelerator.split('+');
      const last = parts[parts.length - 1];
      return {
        id,
        code: KEY_CODES[last] ?? `Key${last.toUpperCase()}`,
        shift: parts.includes('Shift'),
        alt: parts.includes('Alt'),
      };
    })
    .sort((a, b) => a.id.localeCompare(b.id));
}

describe('requestPath', () => {
  it('leaves out a host variable or scheme and host (concept §6.7: METHOD path)', () => {
    expect(requestPath('{{host}}/health')).toBe('/health');
    expect(requestPath('{{scheme}}://{{host}}:{{port}}/api/import?full=1')).toBe('/api/import?full=1');
    expect(requestPath('https://meine.example.de/swagger/open_api_schema.yaml')).toBe('/swagger/open_api_schema.yaml');
    expect(requestPath('http://localhost:8787')).toBe('/');
    expect(requestPath('{{host}}')).toBe('/');
  });

  it('keeps a URL that starts with its path, and variables inside the path', () => {
    expect(requestPath('/books/{{id}}')).toBe('/books/{{id}}');
    expect(requestPath('{{host}}/books/{{id}}')).toBe('/books/{{id}}');
  });
});

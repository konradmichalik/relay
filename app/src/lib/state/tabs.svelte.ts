// Open tabs with their buffers (M2-05b): text, base hash, dirty, outline, the request under the
// cursor and the response shown for it. Saving and external changes follow concept §6.3.
import { t } from '../i18n';
import type { FileOutline, History, Ipc } from '../ipc/contract';
import type { ResponseState } from '../views';
import { externalAction, fileName } from './files';
import { closeOthers, closeToTheRight, nextActiveAfterClose, openTab, type TabRef } from './tabs';
import type { Toasts } from './toasts.svelte';
import type { WorkspaceStore } from './workspace.svelte';

export interface Tab extends TabRef {
  loaded: boolean;
  text: string;
  savedText: string;
  baseHash: string;
  readOnly: boolean;
  outline: FileOutline | null;
  activeRequest: number | null;
  response: ResponseState;
  runId: string | null;
  history: History | null;
  /** 1-based history position, `null` for the live response. */
  position: number | null;
  /** Text or form view of the editor, kept per tab (⌥⌘F). */
  view: 'text' | 'form';
}

export const OUTLINE_DEBOUNCE_MS = 150;
const CLOSED_MAX = 20;

function emptyTab(path: string): Tab {
  return {
    path,
    preview: false,
    loaded: false,
    text: '',
    savedText: '',
    baseHash: '',
    readOnly: false,
    outline: null,
    activeRequest: null,
    response: { kind: 'idle' },
    runId: null,
    history: null,
    position: null,
    view: 'text',
  };
}

export const isDirty = (tab: Tab): boolean => tab.text !== tab.savedText;

export class TabsStore {
  tabs = $state<Tab[]>([]);
  activePath = $state<string | null>(null);
  /** Bumped to ask the editor to move the cursor to a request (sidebar click). */
  reveal = $state<{ path: string; index: number; seq: number; line?: number } | null>(null);
  active: Tab | null = $derived(this.tabs.find((tab) => tab.path === this.activePath) ?? null);

  #closed: string[] = [];
  #timers = new Map<string, ReturnType<typeof setTimeout>>();
  #outlineSeq = new Map<string, number>();
  private readonly ipc: Ipc;
  private readonly toasts: Toasts;
  private readonly workspace: WorkspaceStore;

  constructor(ipc: Ipc, toasts: Toasts, workspace: WorkspaceStore) {
    this.ipc = ipc;
    this.toasts = toasts;
    this.workspace = workspace;
  }

  get(path: string): Tab | undefined {
    return this.tabs.find((tab) => tab.path === path);
  }

  update(path: string, patch: Partial<Tab>): void {
    this.tabs = this.tabs.map((tab) => (tab.path === path ? { ...tab, ...patch } : tab));
  }

  async open(path: string, preview: boolean): Promise<void> {
    const replaced = preview ? this.tabs.find((tab) => tab.preview && tab.path !== path) : undefined;
    this.tabs = openTab(this.tabs, path, preview, () => emptyTab(path));
    this.activePath = path;
    this.#forgetReveal(path);
    if (replaced) {
      this.#closed = [replaced.path, ...this.#closed].slice(0, CLOSED_MAX);
    }
    const tab = this.get(path);
    if (tab && !tab.loaded) {
      await this.#load(path);
    }
  }

  async openRequest(path: string, index: number, preview: boolean): Promise<void> {
    await this.open(path, preview);
    this.update(path, { activeRequest: index });
    this.reveal = { path, index, seq: (this.reveal?.seq ?? 0) + 1 };
  }

  /** Opens `path` with the cursor at the start of 1-based `line` (a variable's definition). */
  async openLine(path: string, line: number): Promise<void> {
    await this.open(path, false);
    this.reveal = { path, index: -1, line, seq: (this.reveal?.seq ?? 0) + 1 };
  }

  async #load(path: string): Promise<void> {
    try {
      const opened = await this.ipc.readFile(path);
      const readOnly = this.workspace.fileByPath(path)?.readOnly ?? false;
      this.update(path, { loaded: true, text: opened.text, savedText: opened.text, baseHash: opened.hash, readOnly });
      await this.#refreshOutline(path, opened.text);
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('file.openFailed', { name: fileName(path) }), message: String(error), actions: [] });
      this.#remove(path);
    }
  }

  /** Editing keeps a preview tab and refreshes the outline shortly after typing stops. */
  edit(path: string, text: string): void {
    this.update(path, { text, preview: false });
    clearTimeout(this.#timers.get(path));
    this.#timers.set(
      path,
      setTimeout(() => void this.#refreshOutline(path, text), OUTLINE_DEBOUNCE_MS),
    );
  }

  keep(path: string): void {
    this.update(path, { preview: false });
  }

  async #refreshOutline(path: string, text: string): Promise<void> {
    const seq = (this.#outlineSeq.get(path) ?? 0) + 1;
    this.#outlineSeq.set(path, seq);
    const outline = await this.ipc.outline(path, text);
    // A slower answer for older text must not overwrite a newer outline.
    if (this.#outlineSeq.get(path) === seq && this.get(path)) {
      this.update(path, { outline });
      this.workspace.setOutline(path, outline);
    }
  }

  activate(path: string): void {
    if (this.get(path)) {
      this.activePath = path;
      this.#forgetReveal(path);
    }
  }

  /** The editor remounts per tab; a reveal for another file must not replay when it comes back. */
  #forgetReveal(path: string): void {
    if (this.reveal && this.reveal.path !== path) {
      this.reveal = null;
    }
  }

  async save(path = this.activePath): Promise<void> {
    const tab = path ? this.get(path) : undefined;
    if (!tab || !tab.loaded || tab.readOnly || !isDirty(tab)) {
      return;
    }
    const text = tab.text;
    const result = await this.ipc.saveFile(tab.path, text, tab.baseHash);
    if (result.saved) {
      this.update(tab.path, { savedText: text, baseHash: result.hash });
      return;
    }
    this.#conflict(tab.path, result.diskText, result.diskHash, true);
  }

  /** Unsaved edits meet a different disk version: the buffer stays, the user decides. */
  #conflict(path: string, diskText: string, diskHash: string, saving: boolean): void {
    this.toasts.show({
      tone: 'warn',
      title: t('file.conflict.title', { name: fileName(path) }),
      message: t('file.conflict.message'),
      actions: [
        {
          label: t('file.conflict.useDisk'),
          primary: true,
          run: () => {
            this.update(path, { text: diskText, savedText: diskText, baseHash: diskHash });
            void this.#refreshOutline(path, diskText);
          },
        },
        {
          label: t('file.conflict.keepMine'),
          run: () => {
            // The disk version becomes the base, so the next save overwrites it deliberately.
            this.update(path, { baseHash: diskHash, savedText: diskText });
            if (saving) {
              void this.save(path);
            }
          },
        },
      ],
    });
  }

  /** A watched file changed on disk (`WorkspaceEvent.changed`). */
  async externalChange(path: string): Promise<void> {
    const tab = this.get(path);
    if (!tab || !tab.loaded) {
      return;
    }
    const change = await this.ipc.externalChange(tab.baseHash, isDirty(tab), path);
    const action = externalAction(change);
    if (action === 'none') {
      return;
    }
    const disk = await this.ipc.readFile(path);
    if (action === 'reload') {
      this.update(path, { text: disk.text, savedText: disk.text, baseHash: disk.hash });
      await this.#refreshOutline(path, disk.text);
      return;
    }
    this.#conflict(path, disk.text, disk.hash, false);
  }

  renamed(from: string, to: string): void {
    if (this.get(to)) {
      return;
    }
    this.tabs = this.tabs.map((tab) => (tab.path === from ? { ...tab, path: to } : tab));
    if (this.activePath === from) {
      this.activePath = to;
    }
  }

  #remove(path: string): void {
    const index = this.tabs.findIndex((tab) => tab.path === path);
    if (index < 0) {
      return;
    }
    this.activePath = nextActiveAfterClose(this.tabs, index, this.activePath);
    this.tabs = this.tabs.filter((tab) => tab.path !== path);
    clearTimeout(this.#timers.get(path));
  }

  /** Closes a tab; a dirty one asks first through a toast so no edit is lost silently. */
  close(path = this.activePath): void {
    const tab = path ? this.get(path) : undefined;
    if (!tab) {
      return;
    }
    if (isDirty(tab)) {
      this.#askClose(tab);
      return;
    }
    this.#closeNow(tab.path);
  }

  #closeNow(path: string): void {
    this.#closed = [path, ...this.#closed.filter((p) => p !== path)].slice(0, CLOSED_MAX);
    this.#remove(path);
  }

  #askClose(tab: Tab): void {
    this.toasts.show({
      tone: 'warn',
      title: t('file.unsaved.title', { name: fileName(tab.path) }),
      actions: [
        {
          label: t('file.unsaved.save'),
          primary: true,
          run: async () => {
            await this.save(tab.path);
            const saved = this.get(tab.path);
            // A save conflict keeps the tab open with its own toast.
            if (saved && !isDirty(saved)) {
              this.#closeNow(tab.path);
            }
          },
        },
        { label: t('file.unsaved.discard'), run: () => this.#closeNow(tab.path) },
      ],
    });
  }

  closeOthers(path: string): void {
    const index = this.tabs.findIndex((tab) => tab.path === path);
    this.#closeAllBut(closeOthers(this.tabs, index));
    this.activePath = path;
  }

  closeToTheRight(path: string): void {
    const index = this.tabs.findIndex((tab) => tab.path === path);
    this.#closeAllBut(closeToTheRight(this.tabs, index));
    if (!this.get(this.activePath ?? '')) {
      this.activePath = path;
    }
  }

  /** Clean tabs close at once; dirty ones stay open and ask, one toast each. */
  #closeAllBut(kept: readonly Tab[]): void {
    const keptPaths = new Set(kept.map((tab) => tab.path));
    for (const tab of this.tabs.filter((tab) => !keptPaths.has(tab.path))) {
      this.close(tab.path);
    }
  }

  async reopen(): Promise<void> {
    const [path, ...rest] = this.#closed;
    if (!path) {
      return;
    }
    this.#closed = rest;
    if (!this.workspace.fileByPath(path)) {
      return this.reopen();
    }
    await this.open(path, false);
  }

  reset(): void {
    this.tabs = [];
    this.activePath = null;
    this.#closed = [];
  }
}

// The settings sheet (⌘,, concept §6.9), reduced to what works in this build. App-wide entries are
// stored in the webview (the language also in `app.json` for the menu, the update check only
// there, Settings › Network only there); the production pattern belongs to the open folder.
// Trust lives in `TrustStore`.
import { readLanguage, saveLanguage, t } from '../i18n';
import type { AppInfo, ExternalLink, Ipc, Language, UpdateStatus } from '../ipc/contract';
import { setWindowTheme } from '../platform';
import { readFont, readTextSize, readTheme, saveFont, saveTextSize, saveTheme, type Font, type TextSize, type Theme } from './appearance';
import { errorMessage } from './errors';
import { readLaunch, saveLaunch, type LaunchBehaviour } from './launch';
import { NetworkStore } from './network.svelte';
import type { WorkspaceStore } from './workspace.svelte';

export type SettingsSection = 'general' | 'workspace' | 'network' | 'appearance' | 'terminal' | 'privacy' | 'about';

export interface SettingsHooks {
  /** Reloads the window so the new language reaches every string; the folder stays open. */
  reload: () => void;
  /** Whether a tab holds unsaved edits, which a reload would lose. */
  hasUnsaved: () => boolean;
  /** The stored history is gone; views that show it forget it. */
  historyCleared: () => void;
}

export class SettingsStore {
  open = $state(false);
  section = $state<SettingsSection>('general');
  /** The pattern as typed; `saved` is the value the backend accepted. */
  pattern = $state('');
  saved = $state('');
  error = $state<string | null>(null);
  saving = $state(false);
  textSize = $state<TextSize>(readTextSize());
  font = $state<Font>(readFont());
  theme = $state<Theme>(readTheme());
  readonly language: Language = readLanguage();
  languageError = $state<string | null>(null);
  launch = $state<LaunchBehaviour>(readLaunch());
  info = $state<AppInfo | null>(null);
  linkError = $state<string | null>(null);
  historyError = $state<string | null>(null);
  /** Settings › General › Check for updates, a copy of `app.json`. */
  checkForUpdates = $state(false);
  update = $state<UpdateStatus | null>(null);
  checkingUpdates = $state(false);
  updateError = $state<string | null>(null);
  /** Settings › Network, app-wide. */
  readonly network: NetworkStore;

  private readonly ipc: Ipc;
  private readonly workspace: WorkspaceStore;
  private readonly hooks: SettingsHooks;

  constructor(ipc: Ipc, workspace: WorkspaceStore, hooks: SettingsHooks) {
    this.ipc = ipc;
    this.network = new NetworkStore(ipc);
    this.workspace = workspace;
    this.hooks = hooks;
  }

  async show(section: SettingsSection = this.section): Promise<void> {
    this.section = section;
    this.open = true;
    this.error = null;
    if (this.workspace.workspace) {
      await this.load();
    }
  }

  close(): void {
    this.open = false;
  }

  async load(): Promise<void> {
    try {
      const settings = await this.ipc.workspaceSettings();
      this.pattern = settings.productionPattern;
      this.saved = settings.productionPattern;
    } catch (error) {
      this.error = errorMessage(error);
    }
  }

  /** The backend validates the pattern; an accepted one re-marks the environments. */
  async savePattern(): Promise<boolean> {
    const productionPattern = this.pattern.trim();
    if (productionPattern === '') {
      this.error = t('settings.pattern.empty');
      return false;
    }
    this.saving = true;
    this.error = null;
    try {
      await this.ipc.saveWorkspaceSettings({ productionPattern });
      this.pattern = productionPattern;
      this.saved = productionPattern;
      await this.workspace.refresh();
      return true;
    } catch (error) {
      this.error = errorMessage(error);
      return false;
    } finally {
      this.saving = false;
    }
  }

  get languageLocked(): boolean {
    return this.hooks.hasUnsaved();
  }

  /** Stores the language for the menu and the webview, then reloads; refused with unsaved tabs. */
  async setLanguage(language: Language): Promise<void> {
    if (language === this.language || this.languageLocked) {
      return;
    }
    this.languageError = null;
    try {
      await this.ipc.saveAppSettings({ language, checkForUpdates: this.checkForUpdates });
    } catch (error) {
      this.languageError = errorMessage(error);
      return;
    }
    saveLanguage(language);
    this.hooks.reload();
  }

  /** At start: the menu follows the webview's language if `app.json` was lost or is older. */
  async syncLanguage(): Promise<void> {
    try {
      const stored = await this.ipc.appSettings();
      this.checkForUpdates = stored.checkForUpdates;
      if (stored.language !== this.language) {
        await this.ipc.saveAppSettings({ ...stored, language: this.language });
      }
    } catch {
      // The menu keeps its language; the webview is unaffected.
    }
  }

  /** Settings › General opens: the stored setting and the last result, without a request. */
  async loadUpdates(): Promise<void> {
    try {
      this.checkForUpdates = (await this.ipc.appSettings()).checkForUpdates;
      this.update = await this.ipc.updateStatus();
    } catch {
      // The section shows the setting as off; nothing depends on it.
    }
  }

  async setCheckForUpdates(on: boolean): Promise<void> {
    this.updateError = null;
    try {
      await this.ipc.saveAppSettings({ language: this.language, checkForUpdates: on });
      this.checkForUpdates = on;
      this.update = await this.ipc.updateStatus();
    } catch (error) {
      this.updateError = errorMessage(error);
    }
  }

  /**
   * After launch: the backend sends a request only when the setting is on and a day has passed.
   * Resolves with the newer version this call found; a failure stays silent (concept §6.7).
   */
  async checkUpdatesAtLaunch(): Promise<string | null> {
    try {
      const result = await this.ipc.checkForUpdates(false);
      this.update = result.status;
      return result.checked && result.status.kind === 'available' ? result.status.version : null;
    } catch {
      return null;
    }
  }

  /** Check now ignores the daily limit and, unlike the launch check, says why it failed. */
  async checkUpdatesNow(): Promise<void> {
    this.checkingUpdates = true;
    this.updateError = null;
    try {
      this.update = (await this.ipc.checkForUpdates(true)).status;
    } catch (error) {
      this.updateError = errorMessage(error);
    } finally {
      this.checkingUpdates = false;
    }
  }

  setLaunch(launch: LaunchBehaviour): void {
    this.launch = launch;
    saveLaunch(launch);
  }

  setTheme(theme: Theme): void {
    this.theme = theme;
    saveTheme(theme);
    void setWindowTheme(theme === 'system' ? null : theme);
  }

  setFont(font: Font): void {
    this.font = font;
    saveFont(font);
  }

  setTextSize(size: TextSize): void {
    this.textSize = size;
    saveTextSize(size);
  }

  async loadInfo(): Promise<void> {
    if (this.info === null) {
      this.info = await this.ipc.appInfo();
    }
  }

  async openLink(link: ExternalLink): Promise<void> {
    this.linkError = null;
    try {
      await this.ipc.openLink(link);
    } catch (error) {
      this.linkError = errorMessage(error);
    }
  }

  async clearHistory(): Promise<boolean> {
    this.historyError = null;
    try {
      await this.ipc.clearHistory();
      this.hooks.historyCleared();
      return true;
    } catch (error) {
      this.historyError = errorMessage(error);
      return false;
    }
  }
}

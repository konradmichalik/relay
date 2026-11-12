// The settings sheet (⌘,, concept §6.9), reduced to what works in this build: the production
// pattern of the open folder and the text size. Trust lives in `TrustStore`.
import { t } from '../i18n';
import type { Ipc } from '../ipc/contract';
import { readFont, readTextSize, saveFont, saveTextSize, type Font, type TextSize } from './appearance';
import { errorMessage } from './errors';
import type { WorkspaceStore } from './workspace.svelte';

export type SettingsSection = 'workspace' | 'appearance' | 'terminal';

export class SettingsStore {
  open = $state(false);
  section = $state<SettingsSection>('workspace');
  /** The pattern as typed; `saved` is the value the backend accepted. */
  pattern = $state('');
  saved = $state('');
  error = $state<string | null>(null);
  saving = $state(false);
  textSize = $state<TextSize>(readTextSize());
  font = $state<Font>(readFont());

  private readonly ipc: Ipc;
  private readonly workspace: WorkspaceStore;

  constructor(ipc: Ipc, workspace: WorkspaceStore) {
    this.ipc = ipc;
    this.workspace = workspace;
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

  setFont(font: Font): void {
    this.font = font;
    saveFont(font);
  }

  setTextSize(size: TextSize): void {
    this.textSize = size;
    saveTextSize(size);
  }
}

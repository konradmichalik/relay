// Workspace trust prompt rules (M2-15, concept §12.1): sending always works; the prompt names what
// trust would unlock and never blocks the window.
import type { TrustNeeds } from '../ipc/contract';

/** Result error kinds that trust would have avoided. */
export const TRUST_ERROR_KINDS: readonly string[] = ['resolve.env_not_allowed', 'resolve.path_outside_workspace'];

export const isTrustError = (kind: string | null | undefined): boolean => kind != null && TRUST_ERROR_KINDS.includes(kind);

export interface PromptState {
  needs: TrustNeeds | null;
  /** "Not now" was chosen for this folder in this window. */
  dismissed: boolean;
  /** A request failed with a trust error since the last decision. */
  offered: boolean;
}

/** The banner shows for an untrusted folder that uses `$env.*` or outside paths, until dismissed. */
export function showPrompt({ needs, dismissed, offered }: PromptState): boolean {
  if (!needs || needs.trusted) {
    return false;
  }
  if (offered) {
    return true;
  }
  return !dismissed && (needs.envNames.length > 0 || needs.outsidePaths.length > 0);
}

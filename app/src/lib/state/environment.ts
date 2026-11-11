// Environment colour rule (concept §6.4, Foundations board): local neutral, staging-like warn,
// production risk. Production comes from the backend's pattern; "staging-like" uses the same
// whole-word matching (deviation 2026-11-10) so `stage-eu` matches and `stagecoach` does not.
import type { Environment } from '../ipc/contract';

export type EnvironmentTone = 'none' | 'neutral' | 'warn' | 'risk';

const STAGING_WORDS = ['stage', 'staging', 'test', 'testing', 'qa', 'uat', 'preprod', 'preview', 'integration'];

function words(name: string): string[] {
  return name.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
}

export function isStagingLike(name: string): boolean {
  return words(name).some((word) => STAGING_WORDS.includes(word));
}

export function environmentTone(environment: Environment | null): EnvironmentTone {
  if (!environment) {
    return 'none';
  }
  if (environment.production) {
    return 'risk';
  }
  return isStagingLike(environment.name) ? 'warn' : 'neutral';
}

/** The selected name if it still exists, else `null` ("no environment"). */
export function reconcileEnvironment(selected: string | null, environments: readonly Environment[]): string | null {
  if (selected === null) {
    return null;
  }
  return environments.some((env) => env.name === selected) ? selected : null;
}

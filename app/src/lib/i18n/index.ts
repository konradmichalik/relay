import type { Language } from '../ipc/contract';
import { readJson, writeJson } from '../state/storage';
import de from './de.json';
import en from './en.json';

export type MessageKey = keyof typeof en;
export type Locale = 'en' | 'de';
type Catalog = Record<MessageKey, string>;

// `satisfies` makes svelte-check fail when de.json lacks a key of en.json;
// the vitest catches the reverse (extra keys).
const catalogs: Record<Locale, Catalog> = { en, de: de satisfies Catalog };

// The same rule as `menu.rs`: the first preferred language relay ships wins.
export function pickLocale(preferred: readonly string[]): Locale {
  for (const tag of preferred) {
    const language = tag.toLowerCase().split('-')[0];
    if (language === 'de' || language === 'en') {
      return language;
    }
  }
  return 'en';
}

export const LANGUAGES = ['system', 'en', 'de'] as const satisfies readonly Language[];

// The webview keeps its own copy of Settings › General › Language because it needs the locale
// before the first render; `app.json` holds the copy the native menu reads (docs/ipc.md).
const LANGUAGE_KEY = 'relay.language';

const isLanguage = (value: unknown): value is Language => (LANGUAGES as readonly unknown[]).includes(value);

export const readLanguage = (): Language => readJson<Language>(LANGUAGE_KEY, 'system', isLanguage);

export function saveLanguage(language: Language): void {
  writeJson(LANGUAGE_KEY, language);
}

export function resolveLocale(language: Language, preferred: readonly string[]): Locale {
  return language === 'system' ? pickLocale(preferred) : language;
}

const preferred = typeof navigator === 'undefined' ? [] : navigator.languages;

/** Fixed for the life of the page; a language change reloads the window. */
export const locale: Locale = resolveLocale(readLanguage(), preferred);

export function t(key: MessageKey, params: Record<string, string> = {}): string {
  return catalogs[locale][key].replace(/\{(\w+)\}/g, (match, name: string) => params[name] ?? match);
}

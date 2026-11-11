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

const preferred = typeof navigator === 'undefined' ? [] : navigator.languages;

export const locale: Locale = pickLocale(preferred);

export function t(key: MessageKey, params: Record<string, string> = {}): string {
  return catalogs[locale][key].replace(/\{(\w+)\}/g, (match, name: string) => params[name] ?? match);
}

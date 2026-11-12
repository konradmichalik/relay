import { describe, expect, it } from 'vitest';
import de from './de.json';
import en from './en.json';
import { pickLocale, resolveLocale } from './index';

const placeholders = (message: string): string[] => (message.match(/\{\w+\}/g) ?? []).sort();

describe('message catalog', () => {
  it('has the same keys in every locale', () => {
    expect(Object.keys(de).sort()).toEqual(Object.keys(en).sort());
  });

  it('has no empty messages', () => {
    for (const catalog of [en, de]) {
      for (const [key, message] of Object.entries(catalog)) {
        expect(message.trim(), key).not.toBe('');
      }
    }
  });

  it('keeps the placeholders of every message', () => {
    for (const [key, message] of Object.entries(en)) {
      expect(placeholders(de[key as keyof typeof de]), key).toEqual(placeholders(message));
    }
  });
});

describe('resolveLocale', () => {
  it('uses the chosen language over the system', () => {
    expect(resolveLocale('de', ['en-US'])).toBe('de');
    expect(resolveLocale('en', ['de-DE'])).toBe('en');
  });

  it('follows the system for "system"', () => {
    expect(resolveLocale('system', ['fr-FR', 'de-AT'])).toBe('de');
  });
});

describe('pickLocale', () => {
  it('takes the first supported language', () => {
    expect(pickLocale(['fr-FR', 'de-AT', 'en-US'])).toBe('de');
    expect(pickLocale(['en-GB'])).toBe('en');
  });

  it('falls back to English', () => {
    expect(pickLocale(['fr-FR'])).toBe('en');
    expect(pickLocale([])).toBe('en');
  });
});

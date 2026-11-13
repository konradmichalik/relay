// @vitest-environment jsdom
/// <reference types="node" />
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Icon from './Icon.svelte';
import { ICONS } from './paths';

describe('Icon', () => {
  it('draws a Tabler icon on the 24 px grid at the given size, decorative and in the text colour', () => {
    const { container } = render(Icon, { name: 'player-play', size: 14 });
    const svg = container.querySelector('svg');
    expect(svg?.getAttribute('aria-hidden')).toBe('true');
    expect(svg?.getAttribute('viewBox')).toBe('0 0 24 24');
    expect(svg?.getAttribute('width')).toBe('14');
    expect(svg?.getAttribute('stroke')).toBe('currentColor');
    expect(svg?.querySelectorAll('path').length).toBe(ICONS['player-play'].length);
  });

  it('passes a class on, so callers can spin or rotate it', () => {
    const { container } = render(Icon, { name: 'loader-2', class: 'rl-spin' });
    expect(container.querySelector('svg')?.classList.contains('rl-spin')).toBe(true);
  });
});

// The icon set is Tabler (owner decision, docs/implementation.md §13): components do not draw their own.
describe('icons in components', () => {
  const root = 'src';
  const files: string[] = [];
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir)) {
      const path = join(dir, entry);
      if (statSync(path).isDirectory()) walk(path);
      else if (path.endsWith('.svelte')) files.push(path);
    }
  };
  walk(root);
  // The app mark is a logo, `Icon` is the one place that draws an svg.
  const ALLOWED = ['src/lib/shell/AppMark.svelte', 'src/lib/icons/Icon.svelte'];

  it('draws no svg by hand', () => {
    const offenders = files.filter((file) => !ALLOWED.includes(file) && /<svg\b/.test(readFileSync(file, 'utf8')));
    expect(offenders).toEqual([]);
  });
});

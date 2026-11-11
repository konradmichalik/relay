import { describe, expect, it } from 'vitest';
import {
  closeOthers,
  closeToTheRight,
  filterTabs,
  fittingCount,
  folderSuffixes,
  nextActiveAfterClose,
  openTab,
  tabForDigit,
  visibleTabIndices,
  type TabRef,
} from './tabs';

const create = (): TabRef => ({ path: '', preview: false });
const paths = (tabs: TabRef[]): string[] => tabs.map((tab) => (tab.preview ? `*${tab.path}` : tab.path));

describe('preview tab', () => {
  it('replaces the existing preview tab in place', () => {
    let tabs = openTab([], 'a.http', false, create);
    tabs = openTab(tabs, 'b.http', true, create);
    tabs = openTab(tabs, 'c.http', true, create);
    expect(paths(tabs)).toEqual(['a.http', '*c.http']);
  });

  it('keeps a preview tab when the same file is opened for good', () => {
    let tabs = openTab([], 'b.http', true, create);
    tabs = openTab(tabs, 'b.http', false, create);
    tabs = openTab(tabs, 'c.http', true, create);
    expect(paths(tabs)).toEqual(['b.http', '*c.http']);
  });

  it('does not demote a kept tab to a preview', () => {
    const tabs = openTab(openTab([], 'a.http', false, create), 'a.http', true, create);
    expect(paths(tabs)).toEqual(['a.http']);
  });
});

describe('closing', () => {
  const tabs = ['a', 'b', 'c', 'd'].map((path) => ({ path, preview: false }));

  it('activates the right neighbour, else the left one', () => {
    expect(nextActiveAfterClose(tabs, 1, 'b')).toBe('c');
    expect(nextActiveAfterClose(tabs, 3, 'd')).toBe('c');
    expect(nextActiveAfterClose(tabs, 0, 'c')).toBe('c');
    expect(nextActiveAfterClose([tabs[0]], 0, 'a')).toBeNull();
  });

  it('closes others and to the right', () => {
    expect(paths(closeOthers(tabs, 2))).toEqual(['c']);
    expect(paths(closeToTheRight(tabs, 1))).toEqual(['a', 'b']);
  });
});

describe('folder suffix', () => {
  it('is empty for unique names', () => {
    expect(folderSuffixes(['api/auth.http', 'api/pages.http'])).toEqual(['', '']);
  });

  it('names the parent folder of duplicates', () => {
    expect(folderSuffixes(['api/users.http', 'admin/users.http', 'x.http'])).toEqual(['api', 'admin', '']);
  });

  it('goes up until the folders differ', () => {
    expect(folderSuffixes(['/p/a/api/users.http', '/p/b/api/users.http'])).toEqual(['a/api', 'b/api']);
  });
});

describe('overflow', () => {
  it('fits tabs at their minimum width', () => {
    expect(fittingCount(720)).toBe(10);
    expect(fittingCount(10)).toBe(1);
  });

  it('shows the first tabs when the active one is among them', () => {
    expect(visibleTabIndices(10, 2, 6)).toEqual([0, 1, 2, 3, 4, 5]);
  });

  it('keeps the active tab visible in the last slot', () => {
    expect(visibleTabIndices(10, 8, 6)).toEqual([0, 1, 2, 3, 4, 8]);
  });

  it('shows all tabs when they fit', () => {
    expect(visibleTabIndices(3, 2, 6)).toEqual([0, 1, 2]);
  });

  it('filters the overflow list by path', () => {
    expect(filterTabs(['api/users.http', 'admin/users.http', 'auth.http'], 'ADMIN')).toEqual([1]);
    expect(filterTabs(['a', 'b'], ' ')).toEqual([0, 1]);
  });
});

describe('⌘1 to ⌘9', () => {
  it('jumps to that tab, ⌘9 to the last one', () => {
    expect(tabForDigit(4, 1)).toBe(0);
    expect(tabForDigit(4, 4)).toBe(3);
    expect(tabForDigit(4, 5)).toBeNull();
    expect(tabForDigit(12, 9)).toBe(11);
    expect(tabForDigit(0, 1)).toBeNull();
  });
});

// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import TitleBar from './TitleBar.svelte';

const props = { workspaceName: 'bookshelf', environments: [], environment: null, environmentRequest: 0, onSelectEnvironment: () => {} };

describe('TitleBar logo', () => {
  it('uses the glyph without the dark tile, which is nearly invisible on the title bar', () => {
    render(TitleBar, props);
    expect(document.querySelector('.logo svg.app-mark rect')).toBeNull();
  });

  it('shows the app mark between the sidebar toggle and the workspace switcher, hidden from assistive tech', () => {
    render(TitleBar, props);
    const logo = document.querySelector('.logo');
    expect(logo?.querySelector('svg.app-mark')?.getAttribute('aria-hidden')).toBe('true');
    const toggle = screen.getByRole('button', { name: 'Toggle sidebar (⌘B)' });
    const workspace = screen.getByRole('button', { name: /^Switch workspace/ });
    expect(toggle.compareDocumentPosition(logo as Element) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect((logo as Element).compareDocumentPosition(workspace) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

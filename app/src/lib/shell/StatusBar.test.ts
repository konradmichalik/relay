// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import StatusBar from './StatusBar.svelte';

describe('StatusBar dialect', () => {
  it('names a dialect other than JetBrains next to the format', () => {
    render(StatusBar, { unprotected: [], dialect: 'restClient' });
    const note = screen.getByText('Looks like VS Code REST Client');
    expect(note.getAttribute('title')).toContain('IntelliJ, ijhttp and relay');
  });

  it('says nothing for JetBrains files', () => {
    render(StatusBar, { unprotected: [], dialect: 'jetBrains' });
    expect(screen.queryByText(/Looks like/)).toBeNull();
  });
});

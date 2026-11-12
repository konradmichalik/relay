import { describe, expect, it, vi } from 'vitest';
import { dispatch, hasHandler, isCommandId, registerCommand } from './commands';

describe('command registry', () => {
  it('accepts only known menu ids', () => {
    expect(isCommandId('run.send')).toBe(true);
    expect(isCommandId('run.unknown')).toBe(false);
    expect(isCommandId(42)).toBe(false);
  });

  it('dispatches to the registered handler until it is removed', () => {
    const handler = vi.fn();
    const unregister = registerCommand('view.toggleSidebar', handler);
    dispatch('view.toggleSidebar');
    unregister();
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    dispatch('view.toggleSidebar');
    expect(handler).toHaveBeenCalledTimes(1);
  });

  it('tells which commands have a handler', () => {
    const unregister = registerCommand('help.docs', () => {});
    expect(hasHandler('help.docs')).toBe(true);
    unregister();
    expect(hasHandler('help.docs')).toBe(false);
  });
});

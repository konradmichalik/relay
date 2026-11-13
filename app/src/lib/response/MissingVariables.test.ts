// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import MissingVariables from './MissingVariables.svelte';
import ResponsePanel from './ResponsePanel.svelte';

function setup(environment: string | null) {
  const onUseOnce = vi.fn();
  const onSave = vi.fn(async () => {});
  render(MissingVariables, { names: ['host', 'token'], environment, onUseOnce, onSave });
  return { onUseOnce, onSave };
}

async function fill(): Promise<void> {
  await fireEvent.input(screen.getByLabelText('host'), { target: { value: 'http://localhost' } });
  await fireEvent.input(screen.getByLabelText('token'), { target: { value: 't-1' } });
}

describe('MissingVariables', () => {
  it('asks for every missing name in a masked, labelled input', () => {
    setup('local');
    expect(screen.getByLabelText<HTMLInputElement>('host').type).toBe('password');
    expect(screen.getByLabelText<HTMLInputElement>('token').type).toBe('password');
  });

  it('shows the values on request', async () => {
    setup('local');
    await fireEvent.click(screen.getByLabelText('Show values'));
    expect(screen.getByLabelText<HTMLInputElement>('host').type).toBe('text');
  });

  it('sends once with the entered values', async () => {
    const { onUseOnce, onSave } = setup('local');
    await fill();
    await fireEvent.click(screen.getByRole('button', { name: 'Use once' }));
    expect(onUseOnce).toHaveBeenCalledWith({ host: 'http://localhost', token: 't-1' });
    expect(onSave).not.toHaveBeenCalled();
  });

  it('saves the entered values to the private env file', async () => {
    const { onUseOnce, onSave } = setup('local');
    await fill();
    await fireEvent.click(screen.getByRole('button', { name: 'Save to private env file' }));
    expect(onSave).toHaveBeenCalledWith({ host: 'http://localhost', token: 't-1' });
    expect(onUseOnce).not.toHaveBeenCalled();
  });

  it('disables saving without an environment and says why', () => {
    setup(null);
    const save = screen.getByRole<HTMLButtonElement>('button', { name: 'Save to private env file' });
    expect(save.disabled).toBe(true);
    const reason = document.getElementById(save.getAttribute('aria-describedby') ?? '');
    expect(reason?.textContent).toBe('Select an environment to save values for it.');
  });
});

describe('MissingVariables with names that are paths', () => {
  it('asks only for the plain names and explains the others instead of offering a value that cannot resolve', async () => {
    const onUseOnce = vi.fn();
    render(MissingVariables, { names: ['host', 'user.token'], environment: 'local', onUseOnce, onSave: vi.fn(async () => {}) });
    expect(screen.queryByLabelText('user.token')).toBeNull();
    expect(screen.getByText('user.token').closest('li')?.textContent).toContain('Cannot be set here');
    await fireEvent.input(screen.getByLabelText('host'), { target: { value: 'http://localhost' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Use once' }));
    expect(onUseOnce).toHaveBeenCalledWith({ host: 'http://localhost' });
  });

  it('offers no actions when every missing name is a path', () => {
    render(MissingVariables, { names: ['user.token', 'items[0].id'], environment: 'local', onUseOnce: vi.fn(), onSave: vi.fn(async () => {}) });
    expect(screen.queryByRole('button')).toBeNull();
    expect(screen.queryByLabelText('Show values')).toBeNull();
    expect(screen.getAllByText(/Cannot be set here/)).toHaveLength(2);
  });
});

describe('ResponsePanel with a send refused for missing variables', () => {
  it('offers the values form when the shell passes the actions', async () => {
    const onUseOnce = vi.fn();
    render(ResponsePanel, {
      state: { kind: 'refused', error: { kind: 'resolve.missing_variable', message: 'variable `host` not defined', missingVariables: ['host'] } },
      history: null,
      position: null,
      onNavigate: vi.fn(),
      onCancel: vi.fn(),
      historyBodyUrl: () => '',
      onSaveBody: vi.fn(),
      missing: { environment: null, onUseOnce, onSave: vi.fn(async () => {}) },
    });
    await fireEvent.input(screen.getByLabelText('host'), { target: { value: 'http://localhost' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Use once' }));
    expect(onUseOnce).toHaveBeenCalledWith({ host: 'http://localhost' });
  });
});

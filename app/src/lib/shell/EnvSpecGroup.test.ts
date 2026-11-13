// @vitest-environment jsdom
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { EnvFile } from '../ipc/contract';
import type { SpecSummary } from '../ipc/spec-contract';
import EnvSpecGroup from './EnvSpecGroup.svelte';

const env = (relative: string, kind: EnvFile['kind'], gitignored = true): EnvFile => ({ path: `/w/${relative}`, relative, kind, gitignored });
const spec = (id: string, over: Partial<SpecSummary> = {}): SpecSummary => ({
  id,
  source: { kind: 'file', path: `/w/${id}`, relative: id },
  state: 'ready',
  title: null,
  version: 'openApi31',
  apiVersion: null,
  operationCount: 24,
  problems: [],
  ...over,
});

function setup(over: Partial<Parameters<typeof render<typeof EnvSpecGroup>>[1]> = {}) {
  const props = {
    envFiles: [env('http-client.env.json', 'public', false), env('http-client.private.env.json', 'private')],
    environment: 'local',
    specs: [spec('openapi.yaml')],
    coverage: { covered: 9, total: 24, uncovered: [] },
    onOpenVariables: vi.fn(),
    onOpenSpec: vi.fn(),
    onOpenSettings: vi.fn(),
    onCopy: vi.fn(),
    ...over,
  };
  render(EnvSpecGroup, props as never);
  return props;
}

describe('EnvSpecGroup', () => {
  it('lists the env files with a key icon and names the active environment on the private one', () => {
    setup();
    const group = screen.getByRole('group', { name: 'Environment & spec' });
    const rows = within(group).getAllByRole('button');
    expect(rows.map((row) => row.querySelector('.name')?.textContent)).toEqual(['http-client.env.json', 'http-client.private.env.json', 'openapi.yaml']);
    expect(rows[0].querySelector('svg')).not.toBeNull();
    expect(rows[1].querySelector('.badge')?.textContent).toBe('local');
    expect(rows[0].querySelector('.badge')).toBeNull();
  });

  it('opens the variables from an env file and the spec itself from a spec', async () => {
    const props = setup();
    await fireEvent.click(screen.getByRole('button', { name: /http-client\.env\.json/ }));
    expect(props.onOpenVariables).toHaveBeenCalledWith(expect.objectContaining({ relative: 'http-client.env.json' }));
    await fireEvent.click(screen.getByRole('button', { name: /openapi\.yaml/ }));
    expect(props.onOpenSpec).toHaveBeenCalledWith(expect.objectContaining({ id: 'openapi.yaml' }));
  });

  it('shows covered over total for a single ready spec, and the operation count when several exist', () => {
    setup();
    expect(screen.getByRole('button', { name: /openapi\.yaml/ }).querySelector('.badge')?.textContent).toBe('9/24');
  });

  it('shows the operation count per spec when there are several, and marks an invalid one', () => {
    setup({ specs: [spec('api/openapi.yaml', { operationCount: 24 }), spec('legacy/swagger.json', { operationCount: 3 }), spec('docs/broken.yaml', { state: 'invalid', operationCount: 0, problems: [{ code: 'spec.invalid_syntax', severity: 'error', message: 'expected a value', file: 'docs/broken.yaml', line: 12, column: 5 }] })] });
    const rows = within(screen.getByRole('group', { name: 'Environment & spec' })).getAllByRole('button');
    const names = rows.map((row) => row.querySelector('.name')?.textContent);
    expect(rows[names.indexOf('api/openapi.yaml')].querySelector('.badge')?.textContent).toBe('24');
    expect(rows[names.indexOf('legacy/swagger.json')].querySelector('.badge')?.textContent).toBe('3');
    const broken = rows[names.indexOf('docs/broken.yaml')];
    expect(broken.querySelector('.badge')?.textContent).toBe('!');
    expect(broken.getAttribute('aria-label')).toContain('expected a value');
  });

  it('warns about a private env file that no .gitignore covers', () => {
    setup({ envFiles: [env('shelves/http-client.private.env.json', 'private', false)] });
    const row = screen.getByRole('button', { name: /shelves\/http-client\.private\.env\.json/ });
    expect(row.getAttribute('aria-label')).toContain('.gitignore');
    expect(row.querySelector('.warn')).not.toBeNull();
  });

  it('renders nothing when the folder has neither env files nor specs', () => {
    setup({ envFiles: [], specs: [] });
    expect(screen.queryByRole('group', { name: 'Environment & spec' })).toBeNull();
  });
});

describe('EnvSpecGroup context menus', () => {
  const items = () => screen.getAllByRole('menuitem').map((item) => item.textContent?.trim());

  it('offers the variables and both paths on an env file', async () => {
    const props = setup();
    await fireEvent.contextMenu(screen.getByRole('button', { name: /http-client\.private\.env\.json/ }));
    expect(items()).toEqual(['Show variables', 'Copy path', 'Copy relative path']);
    expect(screen.getAllByRole('menuitem').filter((item) => !item.querySelector('svg.icon'))).toEqual([]);
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Show variables' }));
    expect(props.onOpenVariables).toHaveBeenCalledWith(expect.objectContaining({ relative: 'http-client.private.env.json' }));
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('copies the absolute path of an env file', async () => {
    const props = setup();
    await fireEvent.contextMenu(screen.getByRole('button', { name: /http-client\.env\.json/ }));
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Copy path' }));
    expect(props.onCopy).toHaveBeenCalledWith('/w/http-client.env.json');
  });

  it('offers the spec, its settings and its location on a spec', async () => {
    const props = setup();
    await fireEvent.contextMenu(screen.getByRole('button', { name: /openapi\.yaml/ }));
    expect(items()).toEqual(['Show spec', 'Spec settings …', 'Copy location']);
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Spec settings …' }));
    expect(props.onOpenSettings).toHaveBeenCalledOnce();
    await fireEvent.contextMenu(screen.getByRole('button', { name: /openapi\.yaml/ }));
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Copy location' }));
    expect(props.onCopy).toHaveBeenCalledWith('openapi.yaml');
  });
});

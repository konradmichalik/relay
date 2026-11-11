// Test helper: the in-memory mock with the wave 3 methods replaced by deterministic stubs, so the
// shell tests do not depend on how the mock models trust, settings or cURL.
import type { HttpFile, Ipc, TrustNeeds } from '../ipc/contract';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';

export interface Fake {
  ipc: Ipc;
  mock: MockIpc;
  /** Emits a `relay open <path>` request to the registered listener. */
  openRequest: (path: string) => void;
}

export const UNTRUSTED: TrustNeeds = { trusted: false, envNames: ['API_TOKEN'], outsidePaths: ['../shared/body.json'] };

export function fakeIpc(overrides: Partial<Ipc> = {}): Fake {
  const mock = new MockIpc({ stepDelayMs: 0 });
  let openListener: ((path: string) => void) | null = null;
  let trust: TrustNeeds = { ...UNTRUSTED };
  let pattern = 'prod|production|live';
  const stubs: Partial<Ipc> = {
    trustNeeds: async () => trust,
    setTrust: async (trusted) => {
      trust = { ...trust, trusted };
    },
    workspaceSettings: async () => ({ productionPattern: pattern }),
    saveWorkspaceSettings: async ({ productionPattern }) => {
      pattern = productionPattern;
    },
    importCurl: async (command) =>
      command.trim().startsWith('curl ')
        ? { ok: true, text: `GET ${command.trim().split(/\s+/).pop()}\n` }
        : { ok: false, message: 'not a curl command' },
    createFile: async (relative): Promise<HttpFile> => {
      const path = `${MOCK_ROOT}/${relative}`;
      mock.simulateExternalWrite(path, '');
      return { path, relative, readOnly: false, outsideRoot: false, requestCount: 0, lastRun: 'notRun' };
    },
    onOpenRequest: async (listener) => {
      openListener = listener;
      return () => {
        openListener = null;
      };
    },
    explainVariable: async () => null,
  };
  const ipc = Object.assign(mock, stubs, overrides) as unknown as Ipc;
  return { ipc, mock, openRequest: (path) => openListener?.(path) };
}

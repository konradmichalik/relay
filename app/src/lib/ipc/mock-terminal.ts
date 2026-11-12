// The command line tool in the IPC mock: a fake `/usr/local/bin/relay` that install and uninstall
// flip, with the refusals of `cli_install.rs` (Homebrew, a foreign relay, not this app's link).
import type { CliState, CliStatus, IjhttpInfo } from './contract';
import type { MockError } from './mock-wave3';

export const MOCK_LINK_PATH = '/usr/local/bin/relay';
export const MOCK_IJHTTP: IjhttpInfo = { path: '/opt/homebrew/bin/ijhttp', version: '2025.2 (252.23892.409)' };

const PATHS: Record<CliState, string | null> = {
  installed: MOCK_LINK_PATH,
  stale: MOCK_LINK_PATH,
  homebrew: '/opt/homebrew/bin/relay',
  other: MOCK_LINK_PATH,
  notInstalled: null,
};

export class MockCli {
  private state: CliState;
  private readonly bundled: boolean;

  constructor(state: CliState = 'notInstalled', bundled = true) {
    this.state = state;
    this.bundled = bundled;
  }

  status(): CliStatus {
    return { state: this.state, path: PATHS[this.state], linkPath: MOCK_LINK_PATH, bundled: this.bundled };
  }

  install(): CliStatus {
    if (!this.bundled) throw error('cli.not_bundled', 'this build does not include the command line tool');
    if (this.state === 'homebrew') throw error('cli.homebrew', `relay is installed with Homebrew at ${PATHS.homebrew}; nothing changed`);
    if (this.state === 'other') throw error('cli.conflict', `${MOCK_LINK_PATH} is another relay, not this app's; nothing changed`);
    this.state = 'installed';
    return this.status();
  }

  uninstall(): CliStatus {
    if (this.state !== 'installed') throw error('cli.not_ours', `${MOCK_LINK_PATH} is not a link to this app; nothing removed`);
    this.state = 'notInstalled';
    return this.status();
  }
}

function error(kind: string, message: string): MockError {
  return { kind, message };
}

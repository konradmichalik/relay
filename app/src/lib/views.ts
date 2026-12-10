// Props shared between the shell (state, App.svelte) and the editor and response components, so
// they can be built in parallel. Data shapes come from ipc/contract.ts.
import type { BodySource, FileOutline, History, PlannedRequest, ReceivedResponse, RequestOutline, RequestResult, ResponseDiff, StartError, TransportPhase } from './ipc/contract';
import type { OperationDocs, OperationRef, RequestSpecMatch, SpecEndpoint } from './ipc/spec-contract';
import type { RunOutcome, RunView } from './state/runner';

/** What the response panel knows from the specs about the request it shows (concept §7.4). */
export interface SpecView {
  match: RequestSpecMatch;
  /** Docs of the matched operation; `null` while loading or without one operation. */
  docs: OperationDocs | null;
  /** Docs of the request whose response is shown, for the body hover; it can differ from `match`. */
  bodyDocs: OperationDocs | null;
  /** Bumped by the block header label: show the Docs tab. */
  docsRequest: number;
  /** The chooser of an ambiguous match; `null` forgets the choice. */
  onChoose: (operation: OperationRef | null) => void;
}

/** What the editor shows and offers from the specs: header labels and completion. */
export interface EditorSpec {
  /** Matches of this file's requests; empty without specs. */
  matches: RequestSpecMatch[];
  /** Every documented endpoint, for completion on the request line. */
  endpoints: SpecEndpoint[];
  /** Docs of an operation, for parameter and body completion. */
  docs: (operation: OperationRef) => Promise<OperationDocs | null>;
  /** The header label of a matched request was clicked: show its docs. */
  onShowDocs: (index: number) => void;
  /** The header chooser of an ambiguous request. */
  onChoose: (index: number, operation: OperationRef | null) => void;
}

/** What the response panel shows for the request the user last sent from the active tab. */
export type ResponseState =
  | { kind: 'idle' }
  /** `phase` is the last `requestPhase` event, `null` before the first one. */
  | { kind: 'sending'; method: string; url: string; startedAt: number; phase: TransportPhase | null }
  | {
      kind: 'done';
      method: string;
      url: string;
      /** `null` when nothing came back (transport error, cancelled). */
      response: ReceivedResponse | null;
      result: RequestResult;
      /** `relay-body://` URL of the body, `null` without a response. */
      bodyUrl: string | null;
      /** Where the body is kept, for saving it; `null` without a response. */
      bodySource: BodySource | null;
      /** When the request finished, milliseconds since the epoch. */
      finishedAt?: number;
    }
  | { kind: 'refused'; error: StartError };

/** Props of `editor/Editor.svelte`. */
export interface EditorProps {
  path: string;
  text: string;
  outline: FileOutline | null;
  readOnly: boolean;
  onChange: (text: string) => void;
  /** ⌘↵ or the inline Send action; `index` is `RequestOutline.index`. */
  onSend: (index: number) => void;
  /** The cursor moved into another request block (or out of all of them). */
  onActiveRequest?: (index: number | null) => void;
  /** Move the cursor to the start of request `index`, or of 1-based `line` when set; a new `seq` repeats it. */
  reveal?: { index: number; seq: number; line?: number } | null;
  /** 1-based cursor position for the status bar. */
  onCursor?: (line: number, column: number) => void;
  /** Hover and ⌘I on `{{name}}`; byte offset into the current text. */
  explainVariable?: (offset: number, text: string) => Promise<import('./ipc/contract').VariableInfo | null>;
  /** Hover and ⌘I on the path of a handler or body file: show the file the path names, as written. */
  showFile?: (reference: string) => void;
  /** Pasted text that looks like a cURL command; returns the `.http` text to insert, or `null` to paste as is. */
  convertPaste?: (text: string) => Promise<string | null>;
  /** Spec matches and completion; absent without specs. */
  spec?: EditorSpec | null;
  /** The latest result of each request in the block headers, by `RequestOutline.index`. */
  results?: ReadonlyMap<number, import('./state/resultChip').ResultChip>;
  /** Text to insert at the end of the document (palette "create request"); a new `seq` inserts again. */
  insert?: { text: string; seq: number } | null;
}

/** Props of `response/ResponsePanel.svelte`. */
export interface ResponsePanelProps {
  state: ResponseState;
  /** History of the active request, oldest first; the newest is `m / m`. */
  history: History | null;
  /** 1-based position shown when browsing history, `null` for the live response. */
  position: number | null;
  onNavigate: (position: number | null) => void;
  onCancel: () => void;
  /** Builds the body URL of a history entry. */
  historyBodyUrl: (entryId: string) => string;
  /** Save the body shown, through the native save dialog. */
  onSaveBody: (source: BodySource, suggestedName: string) => void;
  /** Show the handler file a script error points into, at its line; absent leaves the location as text. */
  onShowFile?: (file: string, line: number | null) => void;
  /** Actions of a send refused for missing variables (concept §6.7); without them only the names show. */
  missing?: MissingVariableActions;
  /** Reopens the runner with the last run; absent before the first run. */
  lastRun?: LastRunLink | null;
  /** "Insert as client.test" of the spec check; absent hides the action. */
  onInsertSchemaCheck?: () => void;
  /** Spec docs for the request; absent when no spec matches anything. */
  spec?: SpecView | null;
  /** Compares two history entries of `key` for the Diff tab; absent hides the tab. */
  diffHistory?: (key: string, currentId: string, baseId: string) => Promise<ResponseDiff>;
}

/** The "Last run" entry in the response header: the runner keeps its last run after "‹ Response". */
export interface LastRunLink {
  label: string;
  outcome: RunOutcome;
  onOpen: () => void;
}

/** Props of `runner/RunnerPanel.svelte`, shown in place of the response panel (D9). */
export interface RunnerPanelProps {
  run: RunView;
  /** "Stop at first failure" for the next run (`bail`). */
  bail: boolean;
  onBail: (bail: boolean) => void;
  /** "Failures only"; kept by the runner, so reopening it keeps the filter. */
  failuresOnly: boolean;
  onFailuresOnly: (failuresOnly: boolean) => void;
  /** The outline entry of a planned request (method, URL); `null` until its file's outline is loaded. */
  requestFor: (planned: PlannedRequest) => RequestOutline | null;
  /** "‹ Response" and ⎋. */
  onBack: () => void;
  onCancel: () => void;
  onRerunFailed: () => void;
  onRunAgain: () => void;
  onExportJunit: () => void;
  /** Opens the file of a row with the cursor on its request. */
  onOpenRow: (planned: PlannedRequest) => void;
  /** Writes the CLI command to the clipboard. */
  copy: (text: string) => Promise<void>;
}

export interface MissingVariableActions {
  /** The selected environment; saving to the private env file needs one. */
  environment: string | null;
  /** Sends the refused request again with these values for this send only. */
  onUseOnce: (values: Record<string, string>) => void;
  /** Saves the values to the private env file, then sends again. */
  onSave: (values: Record<string, string>) => Promise<void>;
}

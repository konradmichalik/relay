// Props shared between the shell (state, App.svelte) and the editor and response components, so
// they can be built in parallel. Data shapes come from ipc/contract.ts.
import type { FileOutline, History, ReceivedResponse, RequestResult, StartError } from './ipc/contract';

/** What the response panel shows for the request the user last sent from the active tab. */
export type ResponseState =
  | { kind: 'idle' }
  | { kind: 'sending'; method: string; url: string; startedAt: number }
  | {
      kind: 'done';
      method: string;
      url: string;
      /** `null` when nothing came back (transport error, cancelled). */
      response: ReceivedResponse | null;
      result: RequestResult;
      /** `relay-body://` URL of the body, `null` without a response. */
      bodyUrl: string | null;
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
  /** Move the cursor to the start of request `index`; a new `seq` repeats the same index. */
  reveal?: { index: number; seq: number } | null;
  /** 1-based cursor position for the status bar. */
  onCursor?: (line: number, column: number) => void;
  /** Hover and ⌘I on `{{name}}`; byte offset into the current text. */
  explainVariable?: (offset: number, text: string) => Promise<import('./ipc/contract').VariableInfo | null>;
  /** Pasted text that looks like a cURL command; returns the `.http` text to insert, or `null` to paste as is. */
  convertPaste?: (text: string) => Promise<string | null>;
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
}

// The form view (concept §5.2): one request of the editor text as form values, and the
// structured edits the core writes back losslessly (relay-core `edit`, docs/ipc.md).

export interface QueryParam {
  name: string;
  /** `null` for a parameter without `=`. */
  value: string | null;
}

export interface FormHeader {
  name: string;
  value: string;
}

export type FormBody =
  | { kind: 'none' }
  /** Inline text with `\n` line endings. */
  | { kind: 'text'; text: string }
  /** A body with `< file` parts; edited in the text. */
  | { kind: 'readOnly'; text: string; line: number };

export interface ReadOnlyPart {
  kind: 'preRequestHandler' | 'responseHandler' | 'responseRedirect';
  text: string;
  /** 1-based. */
  line: number;
}

export interface RequestForm {
  /** `RequestOutline.index`. */
  position: number;
  key: string;
  /** The `# @name` value, else the `###` title. */
  name: string | null;
  method: string;
  /** A short-form request without a method. */
  methodImplicit: boolean;
  /** Continuation lines joined. */
  url: string;
  query: QueryParam[];
  headers: FormHeader[];
  body: FormBody;
  readOnly: ReadOnlyPart[];
  /** `false` for requests with errors and for protocols relay does not send. */
  editable: boolean;
}

/** One form change; indices are positions in `RequestForm`'s lists. */
export type RequestEdit =
  | { kind: 'setName'; name: string }
  | { kind: 'setMethod'; method: string }
  | { kind: 'setUrl'; url: string }
  | { kind: 'setQueryParam'; index: number; name: string; value: string | null }
  | { kind: 'addQueryParam'; name: string; value: string | null }
  | { kind: 'removeQueryParam'; index: number }
  | { kind: 'moveQueryParam'; from: number; to: number }
  | { kind: 'setHeader'; index: number; name: string; value: string }
  | { kind: 'addHeader'; name: string; value: string }
  | { kind: 'removeHeader'; index: number }
  | { kind: 'moveHeader'; from: number; to: number }
  | { kind: 'setBody'; text: string };

export interface RequestEditQuery {
  path: string;
  /** The editor text, possibly unsaved. */
  text: string;
  /** `RequestOutline.index`. */
  index: number;
  edit: RequestEdit;
}

export interface FormIpc {
  /** The form values of request `index` in `text`; `null` when there is no such request. */
  requestForm(path: string, text: string, index: number): Promise<RequestForm | null>;
  /**
   * The whole text with `edit` applied, changing only the bytes of the edited part. Rejects with
   * `edit.invalid_value`, `edit.read_only`, `edit.out_of_range`, `edit.unknown_request` or
   * `edit.unsupported` (the result would read back differently).
   */
  editRequest(query: RequestEditQuery): Promise<{ text: string }>;
}

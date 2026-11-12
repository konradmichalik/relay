// The "Diff" response tab: two stored responses of one request compared by `relay_core::diff`
// (docs/ipc.md, "Response diff"). `before` is the base, the older response; `after` the current one.

export type DiffChange = 'added' | 'removed' | 'changed';

/** A header that differs; names compare without case, repeated values are joined with `, `. */
export interface HeaderChange {
  /** As written in the current response, or in the base when it was removed. */
  name: string;
  change: DiffChange;
  before: string | null;
  after: string | null;
  /** Changes on every response (`Date`, `ETag`, request ids); hidden by default. */
  volatile: boolean;
}

/** A JSON value that differs at an RFC 6901 pointer (`""` is the whole body). */
export interface JsonChange {
  pointer: string;
  change: DiffChange;
  /** Absent when added. */
  before?: unknown;
  /** Absent when removed. */
  after?: unknown;
}

/** An array whose length differs; arrays compare by index. */
export interface ArrayLength {
  pointer: string;
  before: number;
  after: number;
}

export interface DiffLine {
  op: 'same' | 'added' | 'removed';
  text: string;
}

/** Changed lines with up to two unchanged lines around them; line numbers start at 1. */
export interface DiffHunk {
  beforeStart: number;
  afterStart: number;
  lines: DiffLine[];
}

export type BodyDiff =
  | { kind: 'equal'; size: number }
  /** `omitted`: changes beyond the first 1000. */
  | { kind: 'json'; changes: JsonChange[]; arrays: ArrayLength[]; omitted: number }
  /** `omitted`: lines beyond the first 2000, counted in `added` and `removed`. */
  | { kind: 'text'; hunks: DiffHunk[]; added: number; removed: number; omitted: number }
  /** Not UTF-8 text (`binary`), or above 256 KiB or too many differing lines (`tooLarge`). */
  | { kind: 'opaque'; reason: 'binary' | 'tooLarge'; beforeSize: number; afterSize: number };

export interface ResponseDiff {
  /** `null` when no response arrived. */
  status: { before: number | null; after: number | null };
  headers: HeaderChange[];
  body: BodyDiff;
  /** A body was stored cut (history keeps 1 MiB), so the body comparison covers only its start. */
  partial: boolean;
}

export interface DiffIpc {
  /** History entry `currentId` of `key` compared with the older entry `baseId`, both as stored. */
  diffHistory(key: string, currentId: string, baseId: string): Promise<ResponseDiff>;
}

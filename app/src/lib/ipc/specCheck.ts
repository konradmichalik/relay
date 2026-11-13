// Spec checks (concept §7.4 "Enrich"): the `schema` object of a result, as the JSON report writes it
// (docs/output-schema.md), and the "Insert schema check as client.test" command (docs/ipc.md).

export type SchemaStatus = 'matches' | 'deviates' | 'undocumentedStatus' | 'noSchema' | 'notInSpec' | 'ambiguous' | 'skipped';

export interface SchemaDeviation {
  /** `user.groups[0]`; `body` for the body itself. */
  path: string;
  /** JSON pointer of the same place, `""` for the body. */
  pointer: string;
  keyword: string;
  expected: string;
  actual: string;
  /** `user.groups: expected array<string>, got string "admin"`. */
  message: string;
}

export interface SchemaResult {
  status: SchemaStatus;
  matchedOperation: { method: string; path: string; operationId: string | null } | null;
  /** The documented response that applied: `200`, `2XX` or `default`. */
  response: string | null;
  schemaName: string | null;
  mediaType: string | null;
  deviations: SchemaDeviation[];
  moreDeviations: number;
  note: string | null;
}

export interface SchemaCheckRequest {
  path: string;
  /** The editor text, possibly unsaved. */
  text: string;
  /** `RequestOutline.index`. */
  index: number;
  method: string;
  operationPath: string;
  status: number;
  /** The spec the request matched; without it the backend takes the first spec documenting the operation. */
  specId?: string;
}

export interface SchemaCheckEdit {
  /** The whole text with the check inserted. */
  text: string;
}

// IPC commands reject with `{ kind, message }` (docs/ipc.md); anything else is shown as text.
import { isRecord } from './storage';

export function errorMessage(error: unknown): string {
  if (isRecord(error) && typeof error.message === 'string') {
    return error.message;
  }
  return error instanceof Error ? error.message : String(error);
}

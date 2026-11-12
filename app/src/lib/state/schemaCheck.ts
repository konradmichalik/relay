// "Insert schema check as client.test" (concept §7.4 "Generate"): the core writes a portable check
// into the response handler of the request the shown response belongs to; the editor gets the text
// as an ordinary, undoable edit of the unsaved buffer.
import { t } from '../i18n';
import type { Ipc, RequestOutline, RequestResult, SchemaCheckRequest } from '../ipc/contract';
import { errorMessage } from './errors';
import type { TabsStore } from './tabs.svelte';
import type { Toasts } from './toasts.svelte';

/** The command for `result`, or `null` when it matched no operation or its request is gone. */
export function schemaCheckRequest(
  path: string,
  text: string,
  requests: RequestOutline[],
  result: RequestResult,
  status: number,
): SchemaCheckRequest | null {
  const operation = result.schema?.matchedOperation;
  const request = requests.find((r) => result.id === `${result.file}#${r.key.replace(/^#/, '')}`);
  if (!operation || !request) {
    return null;
  }
  return { path, text, index: request.index, method: operation.method, operationPath: operation.path, status };
}

export async function insertSchemaCheck(ipc: Ipc, tabs: TabsStore, toasts: Toasts, path: string): Promise<void> {
  const tab = tabs.get(path);
  const response = tab?.response;
  if (!tab || response?.kind !== 'done' || !response.response) {
    return;
  }
  const request = schemaCheckRequest(path, tab.text, tab.outline?.requests ?? [], response.result, response.response.status);
  if (!request) {
    return;
  }
  try {
    const edit = await ipc.insertSchemaCheck(request);
    tabs.edit(path, edit.text);
    toasts.show({ tone: 'info', title: t('response.schema.inserted'), actions: [] });
  } catch (error) {
    toasts.show({ tone: 'warn', title: t('response.schema.insertFailed'), message: errorMessage(error), actions: [] });
  }
}

import { replacePaneSearchParams } from '@app/lib/split-router';
import { getWebOrigin } from '@core/util/webOrigin';
import { tasksTabSearch, tasksTabSearchCodec } from '../tasks-tab-search';

/** The shareable web link that opens Tasks on a saved view. */
export function savedViewLink(id: string): string | undefined {
  const params = tasksTabSearchCodec.serialize({
    ...tasksTabSearch.defaults,
    savedView: id,
  });
  if (!params) return;
  // Shared outside the app, so use the web origin, not tauri://localhost.
  const url = new URL('/app/component/tasks', getWebOrigin());
  replacePaneSearchParams(url.searchParams, [
    { [tasksTabSearch.namespace]: params },
  ]);
  return url.toString();
}

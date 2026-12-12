import { fireAndForget } from '@core/util/fireAndForget';
import type { QueryClient } from '@tanstack/query-core';
import { crmKeys } from './keys';

const readingAgain = new WeakSet<QueryClient>();

/**
 * Reads the CRM again each time access returns after a denial, for as long as
 * `client` lives. Reads made under the denial keep their empty or failed
 * answers otherwise, such as the sidebar's pipelines, which stay mounted
 * through the no-access view and read again only on the next return to the
 * window.
 */
export function readCrmAgainWhenAccessReturns(
  client: QueryClient,
  onAllowedAgain: (listener: () => void) => () => void
): void {
  if (readingAgain.has(client)) return;
  readingAgain.add(client);
  onAllowedAgain(() =>
    fireAndForget(client.invalidateQueries({ queryKey: crmKeys._def }), 'crm')
  );
}

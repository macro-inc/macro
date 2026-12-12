import { createQueryKeys } from '@lukemorales/query-key-factory';

export const connectorKeys = createQueryKeys('connectors', {
  list: null,
  /** An account the viewer manages (an agent teammate), by its user id. */
  managed: (account: string) => [account],
  catalog: (search: string) => [search],
  /** Every catalog app by slug, for connected apps' logos and products. */
  catalogApps: null,
  /** The viewer's apps from a setup Macro no longer runs, to connect again. */
  previous: null,
});

/** The viewer's own list, or the list of an account they manage. */
export function connectorListKey(account?: string) {
  if (account === undefined) return connectorKeys.list.queryKey;
  return connectorKeys.managed(account).queryKey;
}

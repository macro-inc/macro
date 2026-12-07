import { createQueryKeys } from '@lukemorales/query-key-factory';

export const connectorKeys = createQueryKeys('connectors', {
  list: null,
  /** An account the viewer manages (an agent teammate), by its user id. */
  managed: (account: string) => [account],
  /** `native` lists only apps Macro serves natively. */
  catalog: (search: string, native: boolean) => [search, native],
  catalogIcons: null,
});

/** The viewer's own list, or the list of an account they manage. */
export function connectorListKey(account?: string) {
  if (account === undefined) return connectorKeys.list.queryKey;
  return connectorKeys.managed(account).queryKey;
}

import {
  createSearchParamsCodec,
  type SplitReference,
  type SplitSearchUpdate,
} from '@app/lib/split-router';
import { z } from 'zod';

/** The table and view a database link opens on, and the row it shows there. */
export const databaseDetailSearch = {
  namespace: 'database-detail',
  schema: z.object({
    tableId: z.string(),
    viewId: z.string(),
    rowId: z.string(),
  }),
  defaults: { tableId: '', viewId: '', rowId: '' },
};

export const databaseDetailSearchCodec =
  createSearchParamsCodec(databaseDetailSearch);

/** Target coordinates for revealing or opening a specific database row. */
export type DatabaseRowTarget = {
  databaseId: string;
  tableId: string;
  rowId: string;
  viewId?: string;
};

/**
 * Open a database directly on a table targeting a specific row (highlighting
 * it in table view when loaded, or opening its record panel otherwise).
 * Routes through `databaseDetailSearchCodec` so it works in place, in a new
 * split, or when the parent database is already open.
 */
export function openDatabaseRow<R>(
  openWithSplit: (
    content: { type: 'database'; id: string },
    options: {
      preferNewSplit?: boolean;
      search: Record<string, SplitSearchUpdate>;
    }
  ) => R,
  target: DatabaseRowTarget,
  options?: { newSplit?: boolean }
): R {
  return openWithSplit(
    { type: 'database', id: target.databaseId },
    {
      preferNewSplit: options?.newSplit,
      search: {
        [databaseDetailSearch.namespace]: databaseDetailSearchCodec.serialize({
          tableId: target.tableId,
          viewId: target.viewId ?? '',
          rowId: target.rowId,
        }),
      },
    }
  );
}

/**
 * The plain query keys a database link carries: `webUrl()` on a table or
 * view, plus `rowId` for a link to one of the table's rows.
 */
export const DATABASE_LINK_PARAMS = ['tableId', 'viewId', 'rowId'];

/**
 * A database link opened inside the app (an agent reply, a mention) carries
 * its table and view as block params. They stay off the route's external
 * keys, which would keep them in the URL and reopen the link on every reload.
 */
export function withDatabaseLinkParams(
  reference: SplitReference | undefined,
  query: URLSearchParams
): SplitReference | undefined {
  if (reference?.type !== 'database') return reference;
  const params = Object.fromEntries(
    DATABASE_LINK_PARAMS.flatMap((key) => {
      const value = query.get(key);
      return value ? [[key, value]] : [];
    })
  );
  return Object.keys(params).length ? { ...reference, params } : reference;
}

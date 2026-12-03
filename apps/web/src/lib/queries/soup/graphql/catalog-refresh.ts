import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { refreshActiveGraphqlSoupQueries } from './active-queries';
import { soupInputFilters } from './input-readers';

/**
 * Whether a list asks for databases or forms. Both kinds are opt-in: a list
 * gets them only through a positive literal, and every list that does names
 * `include`. A list that names them only to exclude them (`id: NIL`) does not.
 */
export function requestsCatalog(input: unknown): boolean {
  const filters = soupInputFilters(input);
  return [filters?.databaseFilter, filters?.formFilter].some(
    (filter) => filter != null && JSON.stringify(filter).includes('"include":')
  );
}

/**
 * Read again every mounted list of databases or forms. Their writes (create,
 * rename, appearance, trash, move, folder deletion) go through their own
 * services and carry no Soup patch for the lists, and no local index keeps
 * these kinds yet, so the lists read the change from the server.
 */
export function refreshCatalogSoupLists(reason: string) {
  fireAndForget(
    refreshActiveGraphqlSoupQueries({
      where: requestsCatalog,
      trace: Telemetry.captureContext(),
    }),
    `catalog-refresh:${reason}`
  );
}

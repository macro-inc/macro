import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import type { Query, QueryClient } from '@tanstack/solid-query';
import {
  listCanIncludeCrmCompanies,
  listCanIncludeCrmContacts,
} from './list-refresh';

/** What a create can add: a company, a contact of a known company, or
 * either (an import, or a team contact, which an address at a company's
 * domain files under a company the server may create). */
export type CrmCreated = 'company' | 'contact' | 'any';

function canInclude(created: CrmCreated) {
  return (body: unknown) =>
    (created !== 'contact' && listCanIncludeCrmCompanies(body)) ||
    (created !== 'company' && listCanIncludeCrmContacts(body));
}

/** The queue and network exchange each own their reads after a committed write. */
export function refreshCrmCreateLists(
  hasLiveCache: boolean,
  created: CrmCreated,
  outcome?: {
    cacheRevalidates: boolean;
    listsReadAgain: boolean;
  }
) {
  if (outcome?.cacheRevalidates || outcome?.listsReadAgain) return;
  return refreshActiveGraphqlSoupQueries({
    where: canInclude(created),
    unmaintainedOnly: hasLiveCache,
  });
}

/** A company rename, domain edit or merge also changes the company name and
 * ID its contacts' rows carry, which the returned company row cannot update,
 * so contact lists read again even when the cache maintains them. */
export async function refreshCrmCompanyEditLists(
  hasLiveCache: boolean,
  outcome?: {
    cacheRevalidates: boolean;
    listsReadAgain: boolean;
  }
) {
  if (outcome?.cacheRevalidates || outcome?.listsReadAgain) return;
  await Promise.all([
    refreshActiveGraphqlSoupQueries({
      where: (body) =>
        listCanIncludeCrmCompanies(body) && !listCanIncludeCrmContacts(body),
      unmaintainedOnly: hasLiveCache,
    }),
    refreshActiveGraphqlSoupQueries({ where: listCanIncludeCrmContacts }),
  ]);
}

/**
 * Lists outside the normalized cache that a create can add a row to: REST
 * and grouped Soup pages whose filter can list the record, contact search for
 * a contact, and company search for a company. Recently viewed stays: a
 * create views nothing.
 */
export function crmCreateQueryFilter(created: CrmCreated) {
  const includes = canInclude(created);
  return (query: Query): boolean => {
    const key = query.queryKey;
    if (key[0] !== 'soup') return false;
    if (key[1] === 'astItems') return includes(key[3]);
    if (key[1] === 'groupedGroup') return includes(key[6]);
    if (key[1] === 'crmPeople') return created !== 'company';
    if (key[1] !== 'search' || created === 'contact') return false;
    const body = key[3];
    return (
      typeof body === 'object' &&
      body !== null &&
      'include_crm' in body &&
      body.include_crm === true
    );
  };
}

/** Read the lists `crmCreateQueryFilter` names again. */
export function invalidateCrmCreateQueries(
  client: QueryClient,
  created: CrmCreated
) {
  return client.invalidateQueries({ predicate: crmCreateQueryFilter(created) });
}

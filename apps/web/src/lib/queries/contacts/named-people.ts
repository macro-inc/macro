import { fetchContactNamedPeople } from '@service-storage/graphql-contacts';
import { queryOptions, useQueries } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { contactsKeys } from './keys';

/** Most people one name reaches, as the search service resolves it. */
const MAX_PEOPLE_NAMED = 20;
/** How long an answer stands before the name is asked again. */
const NAMED_PEOPLE_STALE_MS = 5 * 60 * 1000;

async function readNamedPeople(
  name: string,
  signal: AbortSignal
): Promise<readonly string[]> {
  const answer = await fetchContactNamedPeople(
    { search: name, limit: MAX_PEOPLE_NAMED },
    signal
  );
  return [
    ...new Set(
      answer.user.contactsNamedBy.map((person) => person.userId.toLowerCase())
    ),
  ];
}

/**
 * The lowercased user ids of the people `name` names in `userId`'s
 * directory, by the rule the search service resolves names with
 * (`contactsNamedBy`), exact names first.
 */
export function namedPeopleQueryOptions(userId: string, name: string) {
  return queryOptions({
    queryKey: contactsKeys.named(userId, name).queryKey,
    queryFn: ({ signal }) => readNamedPeople(name, signal),
    staleTime: NAMED_PEOPLE_STALE_MS,
  });
}

/**
 * The people each of `names` names for `userId`: undefined while a name's
 * first answer is coming. A failed read, a name not among `names`, or no
 * signed-in user names nobody, so nothing waits on them.
 */
export function useNamedPeople(
  userId: Accessor<string | undefined>,
  names: Accessor<readonly string[]>
): (name: string) => readonly string[] | undefined {
  const queries = useQueries(() => ({
    queries: names().map((name) => ({
      ...namedPeopleQueryOptions(userId() ?? '', name),
      enabled: !!userId(),
    })),
  }));
  return (name) => {
    if (!userId()) return [];
    const index = names().indexOf(name);
    if (index === -1) return [];
    const query = queries[index];
    if (!query || query.isPending) return undefined;
    return query.isError ? [] : query.data;
  };
}

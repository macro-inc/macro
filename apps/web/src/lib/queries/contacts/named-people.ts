import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { fetchContactNamedPeople } from '@service-storage/graphql-contacts';
import {
  type QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryReadyGate } from '../gate';
import { contactsKeys } from './keys';

/** Most people one name reaches, as the search service resolves it. */
const MAX_PEOPLE_NAMED = 20;
/** How long an answer stands before the name is asked again. */
const NAMED_PEOPLE_STALE_MS = 5 * 60 * 1000;
/** How long typing settles before its names are asked. */
const NAMES_DEBOUNCE_MS = 300;

/** Each asked name with the user ids of the people it names. */
type NamedSet = {
  people: Readonly<Record<string, readonly string[]>>;
  /** The names whose read failed: they name nobody until asked again. */
  failed: readonly string[];
};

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

/** Every one of `names`, each read through its own cached query; a failed read names nobody. */
async function readNamedSet(
  client: QueryClient,
  userId: string,
  names: readonly string[]
): Promise<NamedSet> {
  const answers = await Promise.allSettled(
    names.map((name) =>
      client.fetchQuery(namedPeopleQueryOptions(userId, name))
    )
  );
  const people = Object.fromEntries(
    names.map((name, index) => {
      const answer = answers[index];
      return [name, answer?.status === 'fulfilled' ? answer.value : []];
    })
  );
  return {
    people,
    failed: names.filter((_, index) => answers[index]?.status === 'rejected'),
  };
}

/** Whether `key` is a set of names asked for `userId`. */
function asksForViewer(key: readonly unknown[], userId: string): boolean {
  const viewers = contactsKeys.namedSet(userId, []).queryKey.slice(0, -1);
  return viewers.every((part, index) => key[index] === part);
}

/**
 * The people each of `names` names for `userId`, one query for the set that
 * keeps the same viewer's last answers while a new set is asked.
 */
export function namedPeopleSetQueryOptions(
  userId: string,
  names: readonly string[]
) {
  return queryOptions({
    queryKey: contactsKeys.namedSet(userId, names).queryKey,
    queryFn: ({ client }) => readNamedSet(client, userId, names),
    // A set with a failed read is stale at once, so it is asked again on the
    // next use or reconnect instead of naming nobody for minutes.
    staleTime: (query: { state: { data?: NamedSet } }) =>
      query.state.data?.failed.length ? 0 : NAMED_PEOPLE_STALE_MS,
    placeholderData: (previous, previousQuery) =>
      previousQuery && asksForViewer(previousQuery.queryKey, userId)
        ? previous
        : undefined,
  });
}

/**
 * Who a name names, undefined while it is being asked; `retryFailed` asks
 * again the names whose last read failed, for a caller that submits the same
 * text again.
 */
export type NamedPeople = ((name: string) => readonly string[] | undefined) & {
  retryFailed: () => void;
};

/**
 * The people each of `names` names for `userId`, asked once typing has
 * settled for `settleMs` (0 for names that change only when submitted):
 * undefined while a name is waiting to be asked or answered. A failed read,
 * a name not among `names`, or no signed-in user names nobody, so nothing
 * waits on them.
 */
export function useNamedPeople(
  userId: Accessor<string | undefined>,
  names: Accessor<readonly string[]>,
  settleMs = NAMES_DEBOUNCE_MS
): NamedPeople {
  const asked = settleMs > 0 ? debouncedDependent(names, settleMs) : names;
  const query = useQuery(() => ({
    ...namedPeopleSetQueryOptions(userId() ?? '', asked()),
    enabled: !!userId() && asked().length > 0,
  }));
  const named = (name: string) => {
    if (!userId() || !names().includes(name)) return [];
    if (!queryReadyGate(query)) return undefined;
    // A name whose read failed is being asked again while the set refetches.
    if (query.isFetching && query.data.failed.includes(name)) return undefined;
    const answers = query.data.people;
    return Object.hasOwn(answers, name) ? answers[name] : undefined;
  };
  const retryFailed = () => {
    if (queryReadyGate(query) && query.data.failed.length > 0)
      fireAndForget(query.refetch(), 'named-people');
  };
  return Object.assign(named, { retryFailed });
}

import type { TraceContext } from '@macro-inc/observability';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupFirstPagesRead,
  refreshActiveGraphqlSoupFirstPages,
  refreshActiveGraphqlSoupQueries,
} from './active-queries';
import {
  someGraphqlLiteral,
  soupInitialOf,
  soupInputFilters,
} from './input-readers';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

const emailTree = (input: unknown) =>
  soupInputFilters(input)?.emailFilter?.tree;

/** A list filtered by sender importance. */
export const inputFiltersByImportance = (input: unknown) =>
  someGraphqlLiteral(
    emailTree(input),
    (literal) => typeof literal.importance === 'boolean'
  );

/** A list filtered by attachment kind. */
export const inputFiltersByAttachment = (input: unknown) =>
  someGraphqlLiteral(
    emailTree(input),
    (literal) => literal.attachment !== undefined
  );

/** Reconcile network readers after the sender filter changes importance. */
export function revalidateMailImportanceLists(
  unmaintainedOnly = false
): Promise<void> {
  return refreshActiveGraphqlSoupQueries({
    where: inputFiltersByImportance,
    unmaintainedOnly,
  });
}

function carriesAttachment(patch: SoupPatch): boolean {
  return (
    patch.__typename === 'SoupUpdated' &&
    patch.item.__typename === 'GraphqlSoupEmailThread' &&
    patch.item.attachments.length > 0
  );
}

/**
 * A host that evaluates Mail locally keeps lists filtered by attachment kind
 * current from the threads' attachment facts. Elsewhere (a desktop or mobile
 * binary whose engine predates them, a cold cache) such a list reads the
 * server and the cache cannot place an arriving thread in it, so mounted lists
 * the cache does not maintain refetch when one arrives. When the cache did not
 * take the push (`cacheApplied` false), maintained lists lack it too and refetch.
 */
export async function revalidateMailAttachmentListsForSoupUpdates(
  patches: readonly SoupPatch[],
  cacheApplied: boolean
): Promise<void> {
  if (!patches.some(carriesAttachment)) return;
  await refreshActiveGraphqlSoupQueries({
    where: inputFiltersByAttachment,
    unmaintainedOnly: cacheApplied,
  });
}

/** A list that shows mail: Mail's tabs and saved views, Home, a record's email. */
const showsMail = (input: unknown) =>
  typeof soupInitialOf(input)?.emailView === 'string';

/**
 * Mail pushed while Soup updates were off (the socket down, or the
 * subscriptions detached) never reached the cache, so neither the lists it
 * keeps nor the server pages show it until they read the server again. Each
 * mounted list that shows mail reads its first page once more, where new mail
 * sorts, and later pages only where that moved their start. A list mounted
 * later reads the server as it mounts.
 */
export function revalidateMailListsAfterMissedUpdates(
  trace: TraceContext,
  signal?: AbortSignal
): Promise<GraphqlSoupFirstPagesRead> {
  return refreshActiveGraphqlSoupFirstPages(showsMail, trace, signal);
}

/** A list of the Spam or Trash folder. */
export const inputListsMailFolder = (input: unknown) => {
  const emailView = soupInitialOf(input)?.emailView;
  return emailView === 'SPAM' || emailView === 'TRASH';
};

/** Lists a newly created entity can join: every list but Spam and Trash, which
 * only provider changes fill (see `revalidateMailFolderLists`). */
export const admitsCreatedEntity = (input: unknown) =>
  !inputListsMailFolder(input);

/**
 * Spam and Trash are server pages: the cache has no folder membership, so a
 * provider change that moves a thread in or out of a folder reaches them only
 * by reading the server again. Their rows' own fields stay live meanwhile.
 */
export function revalidateMailFolderLists(): Promise<void> {
  return refreshActiveGraphqlSoupQueries({
    where: inputListsMailFolder,
    unmaintainedOnly: true,
  });
}

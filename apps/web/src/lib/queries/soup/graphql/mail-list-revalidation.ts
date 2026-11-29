import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { refreshActiveGraphqlSoupQueries } from './active-queries';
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

/** Sender filter writes return the rule, so the cache needs fresh server
 * membership for lists that use the recomputed thread classification. */
export function revalidateMailImportanceLists(): Promise<void> {
  return refreshActiveGraphqlSoupQueries({ where: inputFiltersByImportance });
}

function carriesAttachment(patch: SoupPatch): boolean {
  return (
    patch.__typename === 'SoupUpdated' &&
    patch.item.__typename === 'GraphqlSoupEmailThread' &&
    patch.item.attachments.length > 0
  );
}

/**
 * The local Mail projection has no attachment facts, so a list filtered by
 * attachment kind reads the server and the cache cannot place an arriving
 * thread in it. Mounted lists with that filter refetch when one arrives, and
 * after the Soup socket reconnects, since what it pushed meanwhile is lost.
 */
export function revalidateMailAttachmentLists(): Promise<void> {
  return refreshActiveGraphqlSoupQueries({
    where: inputFiltersByAttachment,
    unmaintainedOnly: true,
  });
}

export async function revalidateMailAttachmentListsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  if (!patches.some(carriesAttachment)) return;
  await revalidateMailAttachmentLists();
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

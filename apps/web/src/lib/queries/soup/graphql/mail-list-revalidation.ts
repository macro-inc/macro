import type { TraceContext } from '@macro-inc/observability';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupFirstPagesRead,
  refreshActiveGraphqlSoupFirstPages,
  refreshActiveGraphqlSoupQueries,
} from './active-queries';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

/** Whether any email literal in a filter tree, negated or not, passes `matches`. */
function someEmailLiteral(
  node: unknown,
  matches: (literal: Record<string, unknown>) => boolean
): boolean {
  if (!isRecord(node)) return false;
  if (isRecord(node.l) && matches(node.l)) return true;
  const and = node['&'];
  const or = node['|'];
  const recurse = (child: unknown) => someEmailLiteral(child, matches);
  return (
    (Array.isArray(and) && and.some(recurse)) ||
    (Array.isArray(or) && or.some(recurse)) ||
    recurse(node['!'])
  );
}

const emailFilter = (body: unknown) => (isRecord(body) ? body.ef : undefined);

const filtersByImportance = (body: unknown) =>
  someEmailLiteral(
    emailFilter(body),
    (literal) => typeof literal.Importance === 'boolean'
  );

const filtersByAttachment = (body: unknown) =>
  someEmailLiteral(
    emailFilter(body),
    (literal) => literal.Attachment !== undefined
  );

/** Sender filter writes return the rule, so the cache needs fresh server
 * membership for lists that use the recomputed thread classification. */
export function revalidateMailImportanceLists(): Promise<void> {
  return refreshActiveGraphqlSoupQueries({ where: filtersByImportance });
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
 * thread in it. Mounted lists with that filter refetch when one arrives.
 */
export async function revalidateMailAttachmentListsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  if (!patches.some(carriesAttachment)) return;
  await refreshActiveGraphqlSoupQueries({
    where: filtersByAttachment,
    unmaintainedOnly: true,
  });
}

/** A list that shows mail: Mail's tabs and saved views, Home, a record's email. */
const showsMail = (body: unknown) =>
  isRecord(body) && typeof body.emailView === 'string';

/**
 * Mail pushed while Soup updates were off (the socket down, or the
 * subscriptions detached) never reached the cache, so neither the lists it
 * keeps nor the server pages show it until they read the server again. Each
 * mounted list that shows mail reads its first page once more, where new mail
 * sorts; its later pages stay as they are. A list mounted later reads the
 * server as it mounts.
 */
export function revalidateMailListsAfterMissedUpdates(
  trace: TraceContext
): Promise<GraphqlSoupFirstPagesRead> {
  return refreshActiveGraphqlSoupFirstPages(showsMail, trace);
}

const listsMailFolder = (body: unknown) =>
  isRecord(body) && (body.emailView === 'spam' || body.emailView === 'trash');

/** Lists a newly created entity can join: every list but Spam and Trash, which
 * only provider changes fill (see `revalidateMailFolderLists`). */
export const admitsCreatedEntity = (body: unknown) => !listsMailFolder(body);

/**
 * Spam and Trash are server pages: the cache has no folder membership, so a
 * provider change that moves a thread in or out of a folder reaches them only
 * by reading the server again. Their rows' own fields stay live meanwhile.
 */
export function revalidateMailFolderLists(): Promise<void> {
  return refreshActiveGraphqlSoupQueries({
    where: listsMailFolder,
    unmaintainedOnly: true,
  });
}

import type { LocalDraft } from '@app/features/email-compose/core/local-draft';
import type { EntityItem } from '@core/context/quickAccess/types';
import type { EmailEntity } from '@entity';
import {
  type CacheHost,
  type EntityFilterOptions,
  readRecordsByKeys,
  type SearchDocumentWire,
  selectRecords,
} from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import {
  type EmailQuickAccessFieldsFragment,
  EmailQuickAccessFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import { sharedThreadsFilters } from '@service-storage/shared-mail-backfill';
import { ResultAsync } from 'neverthrow';
import { localDraftEntities } from './local-draft-entities';

// The rows one page of the cache's Mail index answers (`predicate_index`'s
// 500-row query limit, less the row it reads ahead to see whether more follow).
const MAX_SHARED_THREAD_CHECKS = 499;

// The cache's own record of the viewer's inboxes, which its Mail views scope
// cached threads with. The Mail accounts read writes it.
const VIEWER_INBOXES_QUERY =
  'query QuickAccessViewerInboxes { user { id emailLinks { id } } }';

/** The signed-in account, and its inbox ids once the links read answers
 * (`undefined` until then). */
export type EmailViewer = {
  userId: string | undefined;
  linkIds: readonly string[] | undefined;
};

type EmailThreadHit = {
  recordKey: string;
  record: EmailQuickAccessFieldsFragment;
  document: SearchDocumentWire;
};

/** The threads to list at once and, when hits came from other members'
 * inboxes, every thread to list once the cache says which are shared, with
 * the ids of the threads that read decides. Both lists keep the search's
 * order. */
export type CachedEmailItems = {
  items: EntityItem<EmailEntity>[];
  withShared?: Promise<EntityItem<EmailEntity>[]>;
  pendingIds?: readonly string[];
};

/**
 * Materialize cached thread hits only; matching uses the projection's
 * subject/sender text.
 *
 * The cache also holds threads from other members' inboxes (a CRM record's
 * Team email list normalizes every contributor's thread). A thread is listed
 * when it is in one of the viewer's own or delegated inboxes, as the mail views
 * scope them, or when the cache's Mail Shared view admits it as shared with the
 * viewer. Until the links read answers, the inboxes are the ones the cache
 * holds for `viewer.userId`, so a cold start lists the viewer's cached threads
 * at once; with neither, nothing is listed.
 *
 * The viewer's own threads list at once; the shared ones wait for the share
 * read, which `options` ranks and ends. Once `options.signal` aborts, no
 * share read is sent and an answer that arrives after it lists nothing more.
 */
export async function materializeCachedEmailItems(
  host: Pick<CacheHost, 'readRecordsByKeys' | 'entityFilter' | 'readQuery'>,
  documents: SearchDocumentWire[],
  viewer: EmailViewer,
  options: EntityFilterOptions = {}
): Promise<CachedEmailItems> {
  if (viewer.linkIds ? !viewer.linkIds.length : !viewer.userId)
    return { items: [] };
  // The caller's span is current only until the first await.
  const trace = Telemetry.captureContext();
  const emails = new Map(
    documents
      .filter(
        (document) =>
          document.bucket === 'email' &&
          document.recordKey.startsWith('GraphqlSoupEmailThread:')
      )
      .map((document) => [document.recordKey, document])
  );
  if (!emails.size) return { items: [] };
  const [linkIds, records] = await Promise.all([
    viewer.linkIds ?? cachedViewerInboxes(host, viewer.userId),
    readRecordsByKeys(host, selectRecords(EmailQuickAccessFieldsFragmentDoc), [
      ...emails.keys(),
    ]),
  ]);
  if (!linkIds.length) return { items: [] };
  const viewerLinks = new Set(linkIds);
  const byKey = new Map(
    records.records.map(({ recordKey, record }) => [recordKey, record])
  );
  // In the search's order, which is the order Quick Access ranks them in.
  const threads = [...emails].flatMap(
    ([recordKey, document]): EmailThreadHit[] => {
      const record = byKey.get(recordKey);
      if (record?.__typename !== 'GraphqlSoupEmailThread') return [];
      return [{ recordKey, record, document }];
    }
  );
  const own = (hit: EmailThreadHit) => viewerLinks.has(hit.record.linkId);
  const items = threads.filter(own).map(emailItem);

  // Threads outside the viewer's inboxes list only when shared with them,
  // which the cache answers for all of them in one read. Past one page the
  // best-ranked are checked, so the cap drops the lowest-ranked hits.
  const outsideIds = threads
    .filter((hit) => !own(hit))
    .map(({ record }) => record.id);
  if (!outsideIds.length || options.signal?.aborted) return { items };
  const listWithShared = async () => {
    const shared = await trace.run(() =>
      sharedThreadKeys(host, outsideIds, options)
    );
    return threads
      .filter((hit) => own(hit) || shared.has(hit.recordKey))
      .map(emailItem);
  };
  return { items, withShared: listWithShared(), pendingIds: outsideIds };
}

/** The inbox ids the cache holds for `userId`; none when it holds no such
 * record, or holds another account's. */
async function cachedViewerInboxes(
  host: Pick<CacheHost, 'readQuery'>,
  userId: string | undefined
): Promise<readonly string[]> {
  if (!userId) return [];
  return await Telemetry.span('quick_access.viewer_inboxes', async (span) => {
    const read = await ResultAsync.fromPromise(
      host.readQuery({ query: VIEWER_INBOXES_QUERY, priority: 'user-visible' }),
      (error) => error
    );
    if (read.isErr()) {
      span.setAttr('search.viewer_inboxes.outcome', 'failed');
      span.error('Quick Access viewer inbox read failed');
      return [];
    }
    if (read.value.kind !== 'hit') {
      span.setAttr('search.viewer_inboxes.outcome', 'miss');
      return [];
    }
    const ids = inboxIdsOf(read.value.data, userId);
    span.setAttr('search.viewer_inboxes.outcome', ids ? 'hit' : 'other');
    span.setAttr('search.viewer_inboxes.count', ids?.length ?? 0);
    return ids ?? [];
  });
}

/** `data.user.emailLinks` ids when `data.user` is `userId`. */
function inboxIdsOf(data: unknown, userId: string): string[] | undefined {
  if (!isObject(data) || !isObject(data.user) || data.user.id !== userId)
    return undefined;
  const links = data.user.emailLinks;
  if (!Array.isArray(links)) return undefined;
  const ids = links.map((link) =>
    isObject(link) && typeof link.id === 'string' ? link.id : undefined
  );
  return ids.every((id) => id !== undefined) ? ids : undefined;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function emailItem({
  record,
  document,
}: EmailThreadHit): EntityItem<EmailEntity> {
  return {
    id: record.id,
    kind: 'entity',
    bucket: 'email',
    searchText: document.searchText,
    sortTimestamp: document.timestampMs,
    timestamps: {
      viewedAt: record.viewedAt,
      updatedAt: record.updatedAt,
      createdAt: record.createdAt,
    },
    data: {
      type: 'email',
      id: record.id,
      name: record.name ?? '',
      ownerId: record.ownerId,
      createdAt: record.createdAt,
      updatedAt: record.updatedAt,
      viewedAt: record.viewedAt,
      senderName: record.senderName ?? undefined,
      senderEmail: record.senderEmail ?? undefined,
      linkId: record.linkId,
      isRead: record.isRead,
      isDraft: record.isDraft,
      isImportant: record.isImportant,
      done: !record.inboxVisible,
    },
  };
}

/**
 * Record keys of the threads among `threadIds` that the cache's Mail Shared
 * view admits now, from one page of its index. A thread the cache cannot
 * answer for (no share fact, an incomplete projection, a failed or
 * unsupported read, past the page) is not shared. A share revoked on the
 * server is admitted until the cache learns of it: the thread's record is
 * rewritten without it, or the Shared backfill's full scan invalidates it.
 */
async function sharedThreadKeys(
  host: Pick<CacheHost, 'entityFilter'>,
  threadIds: readonly string[],
  options: EntityFilterOptions
): Promise<ReadonlySet<string>> {
  const checked = threadIds.slice(0, MAX_SHARED_THREAD_CHECKS);
  return await Telemetry.span('quick_access.shared_mail', async (span) => {
    span.setAttr('search.shared_mail.candidate_count', threadIds.length);
    span.setAttr('search.shared_mail.checked_count', checked.length);
    span.setAttr('search.shared_mail.typed', options.priority !== undefined);
    const page = await ResultAsync.fromPromise(
      host.entityFilter(
        {
          filters: sharedThreadsFilters(checked),
          sortMethod: 'UPDATED_AT',
          sortDirection: 'DESC',
          limit: checked.length,
          mail: { view: 'ALL' },
        },
        options
      ),
      (error) => error
    );
    // A newer query replaced this one: whatever came back lists nothing.
    if (options.signal?.aborted) {
      span.setAttr('search.shared_mail.outcome', 'superseded');
      return new Set();
    }
    if (page.isErr()) {
      span.setAttr('search.shared_mail.outcome', 'failed');
      span.error('Quick Access shared mail read failed');
      return new Set();
    }
    span.setAttr('search.shared_mail.outcome', page.value.kind);
    if (page.value.kind !== 'mail-page') return new Set();
    span.setAttr('search.shared_mail.shared_count', page.value.keys.length);
    return new Set(page.value.keys);
  });
}

/** Unsynced working copies have no normalized thread/search record yet. */
export function localDraftQuickAccessItems(
  drafts: readonly LocalDraft[]
): EntityItem<EmailEntity>[] {
  return localDraftEntities(drafts).map((email) => ({
    id: email.id,
    kind: 'entity',
    bucket: 'email',
    searchText: [email.name, email.senderEmail].filter(Boolean).join(' '),
    sortTimestamp: new Date(email.updatedAt ?? 0).getTime(),
    timestamps: { updatedAt: email.updatedAt, createdAt: email.createdAt },
    data: email,
  }));
}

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
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  type EmailQuickAccessFieldsFragment,
  EmailQuickAccessFieldsFragmentDoc,
  QuickAccessViewerInboxesFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import { sharedThreadsFilters } from '@service-storage/shared-mail-backfill';
import { ResultAsync } from 'neverthrow';
import { localDraftEntities } from './local-draft-entities';

// The rows one page of the cache's Mail index answers (`predicate_index`'s
// 500-row query limit, less the row it reads ahead to see whether more follow).
const MAX_SHARED_THREAD_CHECKS = 499;

/** The signed-in account, and its inbox ids once the links read answers
 * (`undefined` until then). */
export type EmailViewer = {
  userId: string | undefined;
  linkIds: readonly string[] | undefined;
};

/** The viewer's inbox ids, or a promise of them while the cache's record of
 * them is read. */
export type ViewerInboxes = readonly string[] | Promise<readonly string[]>;

/** The viewer's inboxes as of one cache revision, read at the rank of the
 * search that asks (`priority` for a typed one). */
export type ReadViewerInboxes = (
  viewer: EmailViewer,
  revision: number,
  options?: Pick<EntityFilterOptions, 'priority'>
) => ViewerInboxes;

type EmailThreadHit = {
  recordKey: string;
  record: EmailQuickAccessFieldsFragment;
  document: SearchDocumentWire;
};

/** The threads to list at once and, when the rest wait on a slower read
 * (which inboxes are the viewer's, or which threads are shared with them),
 * every thread to list once it answers, with the ids of the threads it
 * decides. Both lists keep the engine's search order. */
export type CachedEmailItems = {
  items: EntityItem<EmailEntity>[];
  withShared?: Promise<EntityItem<EmailEntity>[]>;
  pendingIds?: readonly string[];
};

/**
 * The viewer's inboxes: the links read's answer, or until it answers, the ones
 * the cache holds on `GraphqlUser:<userId>`, the record MailAccounts writes
 * and the Mail views' owned scope reads. A typed search reads it at its own
 * rank, and a browse with no query at the default one. The read is made once
 * per user, cache revision and rank, so the queries typed in one revision
 * share it and neither rank waits on the other's; a read that fails or finds
 * no inboxes is made again by the next call. Without a user, or a record for
 * them, the viewer has no inboxes.
 */
export function createViewerInboxes(
  host: Pick<CacheHost, 'readRecordsByKeys'>
): ReadViewerInboxes {
  let latest: { key: string; inboxes: ViewerInboxes } | undefined;
  const readOnce = async (
    key: string,
    userId: string,
    options: Pick<EntityFilterOptions, 'priority'>
  ) => {
    const ids = await cachedViewerInboxes(host, userId, options);
    // An answer without inboxes is not kept: MailAccounts may write the
    // record later in the revision, which moves only on search changes.
    if (latest?.key === key)
      latest = ids?.length ? { key, inboxes: ids } : undefined;
    return ids ?? [];
  };
  return (viewer, revision, options = {}) => {
    if (viewer.linkIds) return viewer.linkIds;
    if (!viewer.userId) return [];
    const key = JSON.stringify([
      viewer.userId,
      revision,
      options.priority ?? null,
    ]);
    if (latest?.key !== key)
      latest = { key, inboxes: readOnce(key, viewer.userId, options) };
    return latest.inboxes;
  };
}

/**
 * Materialize cached thread hits only; matching uses the projection's
 * subject/sender text.
 *
 * The cache can hold threads from other members' inboxes: the Shared
 * backfill caches threads shared with the viewer, and the thread view caches
 * a teammate's thread opened from a CRM record. A thread is listed
 * when it is in one of the viewer's own or delegated inboxes, as the mail views
 * scope them, or when the cache's Mail Shared view admits it as shared with the
 * viewer. While `inboxes` is still a promise (a cold start, before the links
 * read answers), every thread waits for it and the caller lists everything
 * else; with no inboxes, nothing is listed.
 *
 * The viewer's own threads list at once; the shared ones wait for the share
 * read, which `options` ranks and ends. Once `options.signal` aborts, no
 * share read is sent and an answer that arrives after it lists nothing more.
 */
export async function materializeCachedEmailItems(
  host: Pick<CacheHost, 'readRecordsByKeys' | 'entityFilter'>,
  documents: SearchDocumentWire[],
  inboxes: ViewerInboxes,
  options: EntityFilterOptions = {}
): Promise<CachedEmailItems> {
  const pending = inboxes instanceof Promise;
  if (!pending && !inboxes.length) return { items: [] };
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
  const records = await readRecordsByKeys(
    host,
    selectRecords(EmailQuickAccessFieldsFragmentDoc),
    [...emails.keys()]
  );
  const byKey = new Map(
    records.records.map(({ recordKey, record }) => [recordKey, record])
  );
  // In engine search order: the order the cache's search returned the hits,
  // before Quick Access merges them with other buckets and ranks names.
  const threads = [...emails].flatMap(
    ([recordKey, document]): EmailThreadHit[] => {
      const record = byKey.get(recordKey);
      if (record?.__typename !== 'GraphqlSoupEmailThread') return [];
      return [{ recordKey, record, document }];
    }
  );
  if (!pending) return listThreads(host, threads, inboxes, options, trace);
  if (!threads.length || options.signal?.aborted) return { items: [] };
  const listOnceInboxesAnswer = async () => {
    const listed = listThreads(host, threads, await inboxes, options, trace);
    return (await listed.withShared) ?? listed.items;
  };
  return {
    items: [],
    withShared: listOnceInboxesAnswer(),
    pendingIds: threads.map(({ record }) => record.id),
  };
}

function listThreads(
  host: Pick<CacheHost, 'entityFilter'>,
  threads: readonly EmailThreadHit[],
  inboxes: readonly string[],
  options: EntityFilterOptions,
  trace: TraceContext
): CachedEmailItems {
  if (!inboxes.length) return { items: [] };
  const viewerLinks = new Set(inboxes);
  const own = (hit: EmailThreadHit) => viewerLinks.has(hit.record.linkId);
  const items = threads.filter(own).map(emailItem);

  // Threads outside the viewer's inboxes list only when shared with them,
  // which the cache answers for all of them in one read. Past one page the
  // first in engine search order are checked, so the cap drops the last of
  // them in that order, whatever their final rank in Quick Access.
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

/** The inbox ids the cache holds on `GraphqlUser:<userId>`: none when it holds
 * no complete record for them, `undefined` when the read fails. */
async function cachedViewerInboxes(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  userId: string,
  options: Pick<EntityFilterOptions, 'priority'>
): Promise<readonly string[] | undefined> {
  return await Telemetry.span('quick_access.viewer_inboxes', async (span) => {
    span.setAttr('search.viewer_inboxes.typed', options.priority !== undefined);
    const read = await ResultAsync.fromPromise(
      readRecordsByKeys(
        host,
        selectRecords(QuickAccessViewerInboxesFieldsFragmentDoc),
        [`GraphqlUser:${userId}`],
        options
      ),
      (error) => error
    );
    if (read.isErr()) {
      span.setAttr('search.viewer_inboxes.outcome', 'failed');
      span.error('Quick Access viewer inbox read failed');
      return undefined;
    }
    const user = read.value.records[0]?.record;
    if (user?.id !== userId) {
      span.setAttr('search.viewer_inboxes.outcome', user ? 'other' : 'miss');
      return [];
    }
    const ids = user.emailLinks.map((link) => link.id);
    span.setAttr('search.viewer_inboxes.outcome', 'hit');
    span.setAttr('search.viewer_inboxes.count', ids.length);
    return ids;
  });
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

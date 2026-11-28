import type { LocalDraft } from '@app/features/email-compose/core/local-draft';
import type { EntityItem } from '@core/context/quickAccess/types';
import type { EmailEntity } from '@entity';
import {
  type CacheHost,
  readRecordsByKeys,
  type SearchDocumentWire,
  selectRecords,
} from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import { EmailQuickAccessFieldsFragmentDoc } from '@service-storage/graphql/generated/graphql';
import { sharedThreadsFilters } from '@service-storage/shared-mail-backfill';
import { ResultAsync } from 'neverthrow';
import { localDraftEntities } from './local-draft-entities';

// The rows one page of the cache's Mail index answers (`predicate_index`'s
// 500-row query limit, less the row it reads ahead to see whether more follow).
const MAX_SHARED_THREAD_CHECKS = 499;

/**
 * Materialize cached thread hits only; matching uses the projection's
 * subject/sender text.
 *
 * The cache also holds threads from other members' inboxes (a CRM record's
 * Team email list normalizes every contributor's thread). A thread is listed
 * when it is in one of `viewerLinkIds`, the viewer's own or delegated inboxes,
 * as the mail views scope them, or when the cache's Mail Shared view admits it
 * as shared with the viewer. With no inboxes loaded yet nothing is listed.
 */
export async function materializeCachedEmailItems(
  host: Pick<CacheHost, 'readRecordsByKeys' | 'entityFilter'>,
  documents: SearchDocumentWire[],
  viewerLinkIds: readonly string[]
): Promise<EntityItem<EmailEntity>[]> {
  if (!viewerLinkIds.length) return [];
  // The caller's span is current only until the first await.
  const trace = Telemetry.captureContext();
  const viewerLinks = new Set(viewerLinkIds);
  const emails = new Map(
    documents
      .filter(
        (document) =>
          document.bucket === 'email' &&
          document.recordKey.startsWith('GraphqlSoupEmailThread:')
      )
      .map((document) => [document.recordKey, document])
  );
  if (!emails.size) return [];
  const records = await readRecordsByKeys(
    host,
    selectRecords(EmailQuickAccessFieldsFragmentDoc),
    [...emails.keys()]
  );
  const byKey = new Map(
    records.records.map(({ recordKey, record }) => [recordKey, record])
  );
  // In the search's order, which is the order Quick Access ranks them in.
  const threads = [...emails].flatMap(([recordKey, document]) => {
    const record = byKey.get(recordKey);
    if (record?.__typename !== 'GraphqlSoupEmailThread') return [];
    return [{ recordKey, record, document }];
  });

  // Threads outside the viewer's inboxes list only when shared with them,
  // which the cache answers for all of them in one read. Past one page the
  // best-ranked are checked, so the cap drops the lowest-ranked hits.
  const outsideIds = threads
    .filter(({ record }) => !viewerLinks.has(record.linkId))
    .map(({ record }) => record.id);
  const shared = await trace.run(() => sharedThreadKeys(host, outsideIds));

  return threads.flatMap(({ recordKey, record, document }) => {
    if (!viewerLinks.has(record.linkId) && !shared.has(recordKey)) return [];
    return [
      {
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
      },
    ];
  });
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
  threadIds: readonly string[]
): Promise<ReadonlySet<string>> {
  if (!threadIds.length) return new Set();
  const checked = threadIds.slice(0, MAX_SHARED_THREAD_CHECKS);
  return await Telemetry.span('quick_access.shared_mail', async (span) => {
    span.setAttr('search.shared_mail.candidate_count', threadIds.length);
    span.setAttr('search.shared_mail.checked_count', checked.length);
    const page = await ResultAsync.fromPromise(
      host.entityFilter({
        filters: sharedThreadsFilters(checked),
        sortMethod: 'UPDATED_AT',
        sortDirection: 'DESC',
        limit: checked.length,
        mail: { view: 'ALL' },
      }),
      (error) => error
    );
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

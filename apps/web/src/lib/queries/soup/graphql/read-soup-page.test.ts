import { selectRecords } from '@graphql-cache/exchange/record-selection';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { MailItemFieldsFragmentDoc } from '@service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { expect, it } from 'vitest';
import { readMailState } from './mail-state';
import { readSoupPage } from './read-soup-page';

it('does not restore an inbox row from its old preview after a trash response', async () => {
  const timestamp = '2026-01-01T00:00:00Z';
  const snapshot: GraphqlSoupItem = {
    __typename: 'GraphqlSoupEmailThread',
    id: 'thread',
    entityType: 'EMAIL_THREAD',
    displayName: 'Invoice',
    emailName: 'Invoice',
    cacheProjection: null,
    isFavorited: false,
    frecencyScore: null,
    providerId: null,
    ownerId: 'viewer',
    linkId: 'inbox',
    inboxVisible: true,
    hasReceivedMail: true,
    latestInboundMessageTs: timestamp,
    latestOutboundMessageTs: null,
    latestNonSpamMessageTs: timestamp,
    reminderReturnedAt: null,
    createdAt: timestamp,
    updatedAt: timestamp,
    viewedAt: null,
    snippet: null,
    senderEmail: null,
    senderName: null,
    senderPhotoUrl: null,
    isRead: true,
    isDraft: false,
    isImportant: false,
    isSignal: false,
    projectId: null,
    mailAllPreview: null,
    mailDraftPreview: null,
    mailSentPreview: null,
    mailDraftState: null,
    participants: [],
    attachments: [],
    labels: [],
    properties: [],
    notifications: [],
  };
  const key = 'GraphqlSoupEmailThread:thread';
  const revision = parseCacheRevision('1');
  const host = {
    currentRevision: async () => revision,
    readRecordsByKeys: async () => ({
      revision,
      records: [{ recordKey: key, record: snapshot }],
    }),
  };

  const result = await readSoupPage(host, {
    page: {
      kind: 'mail-page',
      revision,
      keys: [key],
      retainedKeys: [],
      nextCursor: null,
      sortTimestamps: [timestamp],
      optimistic: false,
    },
    select: selectRecords(MailItemFieldsFragmentDoc),
    baseline: [snapshot],
    mailView: 'INBOX',
  });

  expect(result).toEqual({ kind: 'ready', revision, records: [] });
});

it('reads independent mail flags together, one bounded batch at a time', async () => {
  const keys = Array.from(
    { length: 501 },
    (_, i) => `GraphqlSoupEmailThread:${i}`
  );
  const release = Promise.withResolvers<void>();
  const batches: number[] = [];
  const revision = parseCacheRevision('1');
  const newer = parseCacheRevision('2');
  const pending = readMailState(
    {
      async readRecordsByKeys({ fragmentName, keys: batch }) {
        batches.push(batch.length);
        await release.promise;
        const recordKey = batch[0];
        if (fragmentName === 'MailReadStateFields') {
          return {
            revision: newer,
            records: [{ recordKey, record: { isRead: false } }],
          };
        }
        if (fragmentName === 'MailInboxStateFields') {
          return {
            revision,
            records: [{ recordKey, record: { inboxVisible: true } }],
          };
        }
        return { revision, records: [] };
      },
    },
    keys
  );
  const started = batches.slice();
  release.resolve();
  const { records, revisions } = await pending;
  expect(started).toEqual([500, 500, 500]);
  expect(batches).toEqual([500, 500, 500, 1, 1, 1]);
  expect(records.get(keys[0])).toEqual({ inboxVisible: true, isRead: false });
  expect(records.get(keys[500])).toEqual({ inboxVisible: true, isRead: false });
  expect(revisions).toHaveLength(6);
  expect(revisions.filter((value) => value !== revision)).toEqual([
    newer,
    newer,
  ]);
});

import 'fake-indexeddb/auto';
import { publishDraftDeleted } from '@queries/email/draft-lifecycle-events';
import {
  beginDraftAttempt,
  emailStorageSession,
  listLocalDrafts,
  localDraftStore,
  markDraftAttemptQueued,
  saveLocalDraft,
} from '@queries/email/local-drafts';
import type { ThreadQueryData, ThreadQueryResult } from '@queries/email/thread';
import type { ApiMessage } from '@service-email/generated/schemas';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { LocalDraft } from '../../email-compose/core/local-draft';
import { createEmailThreadSource } from './thread-source';

/** A discard of the revision `local` holds, which must be recorded. */
async function requestDiscard(local: LocalDraft) {
  const attempt = await beginDraftAttempt(local, 'delete');
  if (!attempt) throw new Error('The discard was not recorded');
  return attempt;
}

vi.mock('@queries/client', () => ({
  queryClient: {
    getQueryData: () => ({ authenticated: true, id: 'owner' }),
    getQueryState: () => undefined,
    getQueryCache: () => ({ subscribe: () => () => {} }),
  },
}));
vi.mock('@queries/calendar/invitations', () => ({
  invalidateInvitationScheduling: vi.fn(),
}));
afterEach(async () => {
  await localDraftStore.clear();
  await localDraftStore.close();
});

function apiMessage(
  id: string,
  overrides: Partial<ApiMessage> = {}
): ApiMessage {
  return {
    db_id: id,
    thread_db_id: 'thread',
    link_id: 'inbox',
    created_at: '2026-09-01T10:00:00Z',
    updated_at: '2026-09-01T10:00:00Z',
    to: [{ email: 'someone@example.com' }],
    cc: [],
    bcc: [],
    draft_generation: 0,
    attachments: [],
    attachments_draft: [],
    attachments_forwarded: [],
    labels: [],
    is_read: true,
    is_draft: false,
    is_sent: false,
    is_starred: false,
    has_attachments: false,
    ...overrides,
  };
}

const query: ThreadQueryResult<ThreadQueryData> = {
  resolvedThreadId: 'thread',
  isResolvingIdentity: false,
  data: {
    thread: {
      db_id: 'thread',
      link_id: 'inbox',
      access_level: 'owner',
      inbox_visible: true,
      has_received_mail: true,
      is_read: true,
      created_at: '2026-09-01T10:00:00Z',
      updated_at: '2026-09-01T10:00:00Z',
      messages: [
        apiMessage('parent'),
        apiMessage('server-draft', {
          is_draft: true,
          replying_to_id: 'parent',
        }),
      ],
    },
    hasMore: false,
  },
  error: null,
  isLoading: false,
  isFetching: false,
  isFetchingNextPage: false,
  isError: false,
  isSuccess: true,
  isEnabled: true,
  hasNextPage: false,
  fetchNextPage: async () => {},
  refetch: async () => {},
};

function openThread() {
  return createRoot((dispose) => ({
    dispose,
    source: createEmailThreadSource(() => 'thread', query),
  }));
}

it('names a draft another tab deleted when no copy here follows it', async () => {
  const view = openThread();
  try {
    await vi.waitFor(() => expect(view.source.thread()).toBeDefined());
    expect(view.source.discardedDrafts().has('server-draft')).toBe(false);
    publishDraftDeleted('server-draft');
    expect(view.source.discardedDrafts().has('server-draft')).toBe(true);
    expect(view.source.discardedDrafts().has('other-draft')).toBe(false);
  } finally {
    view.dispose();
  }
});

it("names a copy's draft by both its ids while it is discarded, and lets it go when the discard is refused", async () => {
  const local = await saveLocalDraft({
    clientHandles: { draftId: 'handle', threadId: 'thread' },
    draft: {
      subject: 'Re: Lunch',
      replying_to_id: 'parent',
      to: [{ email: 'someone@example.com' }],
      body_html: btoa('<p>Not needed</p>'),
    },
    attachments: [],
  });
  const session = await emailStorageSession();
  await localDraftStore.update(session, local.key, (draft) => ({
    ...draft,
    serverDraftId: 'server-draft',
    status: 'synced',
  }));
  const view = openThread();
  const discarded = () => view.source.discardedDrafts();
  try {
    await vi.waitFor(() => expect(view.source.thread()).toBeDefined());
    expect(discarded().size).toBe(0);

    const attempt = await requestDiscard((await listLocalDrafts())[0]);
    await markDraftAttemptQueued(attempt);
    // The Drafts list names the copy by the handle it lists it under.
    publishDraftDeleted('handle', undefined, { queued: true });
    await vi.waitFor(() =>
      expect([...discarded()].sort()).toEqual(['handle', 'server-draft'])
    );

    await localDraftStore.update(session, local.key, (draft) => ({
      ...draft,
      deleteAttemptId: undefined,
      status: 'delete-failed',
    }));
    await vi.waitFor(() => expect(discarded().size).toBe(0));
  } finally {
    view.dispose();
  }
});

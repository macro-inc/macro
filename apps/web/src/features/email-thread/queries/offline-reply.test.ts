import 'fake-indexeddb/auto';
import {
  beginDraftAttempt,
  emailStorageSession,
  forgetLocalDraft,
  listLocalDrafts,
  localDraftStore,
  markDraftAttemptQueued,
  resumeLocalDraft,
  saveLocalDraft,
} from '@queries/email/local-drafts';
import type { ThreadQueryData, ThreadQueryResult } from '@queries/email/thread';
import { createEffect, createMemo, createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { decodeBase64Utf8 } from '../../email-compose/core/decode-base64';
import type { LocalDraft } from '../../email-compose/core/local-draft';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import { mountReplyComposer } from '../../email-compose/tests/reply';
import { message } from '../../email-message/tests/messages';
import { selectThreadMessages } from '../core/thread-messages';
import { createEmailThreadState } from '../primitives/email-thread-state';
import { createThreadDrafts } from '../primitives/thread-drafts';
import { createThreadContext } from '../tests/fixtures';
import { createEmailThreadSource } from './thread-source';

/** A discard of the revision `local` holds, which must be recorded. */
async function requestDiscard(local: LocalDraft, requestedBy?: string) {
  const attempt = await beginDraftAttempt(
    local,
    'delete',
    undefined,
    requestedBy
  );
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
vi.mock('@core/mobile/nativeStagedUpload', () => ({
  getNativeStagedUpload: () => undefined,
}));
afterEach(async () => {
  await localDraftStore.clear();
  await localDraftStore.close();
});

it.each([false, true])(
  'reopens an offline reply after leaving the thread (debounce finished=%s)',
  async (waitForQueue) => {
    const context = createComposeContext();
    context.connectivity.looksOffline = () => true;
    context.drafts.saveLocalDraft = saveLocalDraft;
    context.drafts.saveDraft = vi.fn(async (input) => ({
      ...input.clientHandles,
      inboxId: 'inbox',
      persistence: 'queued',
    }));
    const parent = message('parent');
    const reply = mountReplyComposer(context, () => parent);
    reply.edit('My offline reply');
    await reply.flushLocal();
    expect(context.notices.feedback.failure).not.toHaveBeenCalled();
    if (waitForQueue)
      await vi.waitFor(() =>
        expect(context.drafts.saveDraft).toHaveBeenCalled()
      );
    reply.dispose();
    await reply.flushLocal();
    await vi.waitFor(() => expect(context.drafts.saveDraft).toHaveBeenCalled());
    const stored = await listLocalDrafts();
    expect(stored).toHaveLength(1);
    expect(decodeBase64Utf8(stored[0].content.body_html ?? '')).toContain(
      'My offline reply'
    );
    expect(stored[0]).toMatchObject({
      threadId: 'thread',
      content: {
        replying_to_id: 'parent',
        to: [expect.objectContaining({ email: 'sender@example.com' })],
      },
    });
    const reopened = createRoot((dispose) => {
      const source = createEmailThreadSource(() => 'thread', {
        isSuccess: true,
        isError: false,
        resolvedThreadId: 'thread',
        data: {
          thread: {
            db_id: 'thread',
            link_id: 'inbox',
            access_level: 'owner',
            messages: [parent],
          },
          hasMore: false,
        },
      } as unknown as ThreadQueryResult<ThreadQueryData>);
      const selected = createMemo(() => {
        const thread = source.thread();
        return thread && selectThreadMessages(thread);
      });
      return { dispose, drafts: createThreadDrafts(selected) };
    });
    try {
      await vi.waitFor(() =>
        expect(reopened.drafts.getDraftForMessage('parent')).toBeDefined()
      );
      expect(
        decodeBase64Utf8(
          reopened.drafts.getDraftForMessage('parent')!.body_html_sanitized ??
            ''
        )
      ).toContain('My offline reply');
    } finally {
      reopened.dispose();
    }
  }
);

it('reopens a first-use local draft without sender metadata or any server thread', async () => {
  await saveLocalDraft({
    clientHandles: { draftId: 'first-draft', threadId: 'first-thread' },
    draft: {
      subject: 'First offline draft',
      body_html: btoa('<p>Keep this text</p>'),
    },
    attachments: [],
  });
  await localDraftStore.close();
  const loaded = Promise.withResolvers<void>();
  const reopened = createRoot((dispose) => {
    const source = createEmailThreadSource(() => 'first-thread', {
      isSuccess: false,
      isError: false,
      isLoading: true,
      resolvedThreadId: 'first-thread',
      get data() {
        throw new Error('Pending remote thread must not suspend recovery');
      },
    } as ThreadQueryResult<ThreadQueryData>);
    createEffect(() => {
      if (source.thread()) loaded.resolve();
    });
    return { source, dispose };
  });
  try {
    await loaded.promise;
    expect(reopened.source.thread()?.messages).toHaveLength(1);
    expect(reopened.source.isLoading()).toBe(false);
    expect(reopened.source.thread()?.messages[0]).toMatchObject({
      db_id: 'first-draft',
      subject: 'First offline draft',
      body_html_sanitized: btoa('<p>Keep this text</p>'),
    });
    expect(reopened.source.thread()?.link_id).toBe('');
  } finally {
    reopened.dispose();
  }
});

/**
 * A reply discarded while its save was on the wire: the server still makes a
 * draft, under an ID the copy never learns. A reload before the queue admits
 * the delete leaves the discard only requested.
 */
async function discardedMidSave(admitted: boolean) {
  const local = await saveLocalDraft({
    clientHandles: { draftId: 'discarded', threadId: 'thread' },
    draft: {
      subject: 'Fwd: Lunch',
      replying_to_id: 'parent',
      to: [{ email: 'someone@example.com' }],
      body_html: btoa('<p>Not needed</p>'),
    },
    attachments: [],
  });
  const attempt = await requestDiscard(local, 'composer');
  if (admitted) await markDraftAttemptQueued(attempt);
}

const serverDraft = (
  id: string,
  replyingTo: string,
  updatedAt = '2026-09-01T11:00:00Z'
) =>
  message(id, {
    is_draft: true,
    replying_to_id: replyingTo,
    to: [{ email: 'someone@example.com' }],
    body_html_sanitized: '<p>Not needed</p>',
    updated_at: updatedAt,
  });

function openThread(drafts: ReturnType<typeof message>[]) {
  return createRoot((dispose) => {
    const [served, serve] = createSignal(drafts);
    const source = createEmailThreadSource(() => 'thread', {
      isSuccess: true,
      isError: false,
      resolvedThreadId: 'thread',
      get data() {
        return {
          thread: {
            db_id: 'thread',
            link_id: 'inbox',
            access_level: 'owner',
            messages: [message('parent'), message('other'), ...served()],
          },
          hasMore: false,
        };
      },
    } as unknown as ThreadQueryResult<ThreadQueryData>);
    const selected = createMemo(() => {
      const thread = source.thread();
      return thread && selectThreadMessages(thread);
    });
    return {
      dispose,
      source,
      serve,
      drafts: createThreadDrafts(selected),
      view: createEmailThreadState(createThreadContext(source)),
    };
  });
}

it.each([
  ['requested, as a reload leaves it', false],
  ['admitted by the queue', true],
])(
  'does not reopen a reply discarded mid-save, its delete %s',
  async (_state, admitted) => {
    await discardedMidSave(admitted);
    const reopened = openThread([serverDraft('server-draft', 'parent')]);
    try {
      await vi.waitFor(() => expect(reopened.source.thread()).toBeDefined());
      expect(reopened.drafts.getDraftForMessage('parent')).toBeUndefined();
    } finally {
      reopened.dispose();
    }
  }
);

it('keeps a draft discarded mid-save hidden after its delete, also from a stale read', async () => {
  await discardedMidSave(true);
  const reopened = openThread([serverDraft('server-draft', 'parent')]);
  try {
    await vi.waitFor(() => expect(reopened.source.thread()).toBeDefined());
    // The delete forgets the copy before its commit drops the server's draft.
    await forgetLocalDraft('discarded');
    await saveLocalDraft({
      clientHandles: { draftId: 'later', threadId: 'thread' },
      draft: {
        subject: 'Re: Lunch',
        replying_to_id: 'other',
        body_html: btoa('<p>Another reply</p>'),
      },
      attachments: [],
    });
    await vi.waitFor(() =>
      expect(
        reopened.source.thread()?.messages.map((message) => message.db_id)
      ).toContain('later')
    );
    expect(reopened.drafts.getDraftForMessage('parent')).toBeUndefined();

    reopened.serve([]);
    expect(reopened.drafts.getDraftForMessage('parent')).toBeUndefined();
    // A read from a lagging replica after the delete.
    reopened.serve([serverDraft('server-draft', 'parent')]);
    expect(reopened.drafts.getDraftForMessage('parent')).toBeUndefined();
    reopened.serve([serverDraft('newer-draft', 'parent')]);
    expect(reopened.drafts.getDraftForMessage('parent')?.db_id).toBe(
      'newer-draft'
    );
  } finally {
    reopened.dispose();
  }
});

it('shows the draft again once an edit withdraws the discard', async () => {
  await discardedMidSave(false);
  const reopened = openThread([serverDraft('server-draft', 'parent')]);
  const listed = () =>
    reopened.source.thread()?.messages.map((message) => message.db_id);
  try {
    await vi.waitFor(() => expect(reopened.source.thread()).toBeDefined());
    expect(listed()).not.toContain('server-draft');
    reopened.serve([]);
    const edited = await saveLocalDraft({
      writer: 'composer',
      clientHandles: { draftId: 'discarded', threadId: 'thread' },
      draft: {
        subject: 'Fwd: Lunch',
        replying_to_id: 'parent',
        to: [{ email: 'someone@example.com' }],
        body_html: btoa('<p>Needed after all</p>'),
      },
      attachments: [],
    });
    await vi.waitFor(() => expect(listed()).toContain('discarded'));
    reopened.serve([serverDraft('server-draft', 'parent')]);
    expect(reopened.drafts.getDraftForMessage('parent')?.db_id).toBe(
      'discarded'
    );
    // Its save then learns the server draft, which the discard no longer hides.
    await localDraftStore.update(
      await emailStorageSession(),
      edited.key,
      (draft) => ({ ...draft, serverDraftId: 'server-draft', status: 'synced' })
    );
    await vi.waitFor(() =>
      expect(reopened.drafts.getDraftForMessage('parent')?.db_id).toBe(
        'server-draft'
      )
    );
  } finally {
    reopened.dispose();
  }
});

it('keeps the drafts of other messages while a reply is discarded mid-save', async () => {
  await discardedMidSave(true);
  const reopened = openThread([serverDraft('server-draft', 'other')]);
  try {
    await vi.waitFor(() => expect(reopened.source.thread()).toBeDefined());
    expect(reopened.drafts.getDraftForMessage('other')?.db_id).toBe(
      'server-draft'
    );
  } finally {
    reopened.dispose();
  }
});

/**
 * A reply whose first save went unanswered, so the copy never learned the
 * server draft that save made, and whose copy then came to need a retry.
 */
async function awaitingRetry(
  status: 'failed' | 'unconfirmed' | 'delete-failed'
) {
  const local = await saveLocalDraft({
    clientHandles: { draftId: 'stranded', threadId: 'thread' },
    draft: {
      subject: 'Re: Lunch',
      replying_to_id: 'parent',
      to: [{ email: 'someone@example.com' }],
      body_html: btoa('<p>Not needed</p>'),
    },
    attachments: [],
  });
  await localDraftStore.update(
    await emailStorageSession(),
    local.key,
    (draft) => ({ ...draft, status })
  );
}

it.each(['delete-failed', 'unconfirmed', 'failed'] as const)(
  'opens a reply whose copy is %s as that copy, not as the draft its unanswered save made',
  async (status) => {
    await awaitingRetry(status);
    // The save landed after the copy's last edit, so the server's draft is newer.
    const reopened = openThread([
      serverDraft('server-draft', 'parent', '2099-01-01T00:00:00Z'),
      serverDraft('other-draft', 'other'),
    ]);
    try {
      await vi.waitFor(() =>
        expect(reopened.drafts.getDraftForMessage('parent')).toBeDefined()
      );
      expect(reopened.drafts.getDraftForMessage('parent')?.db_id).toBe(
        'stranded'
      );
      expect(reopened.drafts.getDraftForMessage('other')?.db_id).toBe(
        'other-draft'
      );
    } finally {
      reopened.dispose();
    }
  }
);

it('opens the copy after Retry, before its save learns the server draft', async () => {
  await awaitingRetry('failed');
  await resumeLocalDraft('stranded');
  expect((await listLocalDrafts())[0]).toMatchObject({
    status: 'dirty',
    serverDraftId: undefined,
  });
  const reopened = openThread([
    serverDraft('server-draft', 'parent', '2099-01-01T00:00:00Z'),
  ]);
  try {
    await vi.waitFor(() =>
      expect(reopened.drafts.getDraftForMessage('parent')).toBeDefined()
    );
    expect(reopened.drafts.getDraftForMessage('parent')?.db_id).toBe(
      'stranded'
    );
  } finally {
    reopened.dispose();
  }
});

it.each([
  ['knew its server draft', 'server-draft'],
  ['never learned its server draft', undefined],
] as const)(
  'opens a reply whose discard the server refused, in the view it was discarded from, when its copy %s',
  async (_case, serverDraftId) => {
    await awaitingRetry('failed');
    const session = await emailStorageSession();
    const [copy] = await listLocalDrafts();
    await localDraftStore.update(session, copy.key, (draft) => ({
      ...draft,
      serverDraftId,
      status: 'dirty',
    }));
    const shown = serverDraftId ?? 'stranded';
    const reopened = openThread([
      serverDraft('server-draft', 'parent', '2099-01-01T00:00:00Z'),
    ]);
    const reply = () => reopened.view.drafts.getDraftForMessage('parent');
    try {
      await vi.waitFor(() => expect(reply()?.db_id).toBe(shown));
      // The composer queues the delete, then forgets the reply.
      const attempt = await requestDiscard((await listLocalDrafts())[0]);
      await markDraftAttemptQueued(attempt);
      reopened.view.drafts.deleteDraftForMessage('parent');
      await vi.waitFor(() => expect(reply()).toBeUndefined());

      await localDraftStore.update(session, copy.key, (draft) => ({
        ...draft,
        deleteAttemptId: undefined,
        status: 'delete-failed',
      }));
      await vi.waitFor(() => expect(reply()?.db_id).toBe(shown));
      // Keep editing.
      await resumeLocalDraft('stranded');
      await vi.waitFor(async () =>
        expect((await listLocalDrafts())[0]?.status).toBe('dirty')
      );
      expect(reply()?.db_id).toBe(shown);

      const again = await requestDiscard((await listLocalDrafts())[0]);
      await markDraftAttemptQueued(again);
      reopened.view.drafts.deleteDraftForMessage('parent');
      await vi.waitFor(() => expect(reply()).toBeUndefined());
    } finally {
      reopened.dispose();
    }
  }
);

it.each([
  ['knew its server draft', 'server-draft'],
  ['never learned its server draft', undefined],
] as const)(
  'hides a refused reply that Retry discard discards, and offers it again if that is refused too, when its copy %s',
  async (_case, serverDraftId) => {
    await awaitingRetry('delete-failed');
    const session = await emailStorageSession();
    const [copy] = await listLocalDrafts();
    await localDraftStore.update(session, copy.key, (draft) => ({
      ...draft,
      serverDraftId,
    }));
    const shown = serverDraftId ?? 'stranded';
    const reopened = openThread([
      serverDraft('server-draft', 'parent', '2099-01-01T00:00:00Z'),
    ]);
    const reply = () => reopened.view.drafts.getDraftForMessage('parent');
    const retryDiscard = async () => {
      // The composer requests the discard, forgets the reply, then the queue
      // admits the delete, all before this view's copies catch up.
      const attempt = await requestDiscard((await listLocalDrafts())[0]);
      reopened.view.drafts.deleteDraftForMessage('parent');
      expect(reply()).toBeUndefined();
      await markDraftAttemptQueued(attempt);
      await vi.waitFor(() =>
        expect(reopened.source.refusedDiscards()).toEqual([])
      );
      expect(reply()).toBeUndefined();
    };
    try {
      await vi.waitFor(() => expect(reply()?.db_id).toBe(shown));
      await retryDiscard();

      await localDraftStore.update(session, copy.key, (draft) => ({
        ...draft,
        deleteAttemptId: undefined,
        status: 'delete-failed',
      }));
      await vi.waitFor(() => expect(reply()?.db_id).toBe(shown));

      await retryDiscard();
      await forgetLocalDraft('stranded');
      reopened.serve([]);
      await vi.waitFor(async () => expect(await listLocalDrafts()).toEqual([]));
      expect(reply()).toBeUndefined();
    } finally {
      reopened.dispose();
    }
  }
);

it('shows a newer reply after a discard, also one written in another tab, but never the discarded one', async () => {
  const session = await emailStorageSession();
  const first = await saveLocalDraft({
    clientHandles: { draftId: 'first', threadId: 'thread' },
    draft: {
      subject: 'Re: Lunch',
      replying_to_id: 'parent',
      to: [{ email: 'someone@example.com' }],
      body_html: btoa('<p>Not needed</p>'),
    },
    attachments: [],
  });
  await localDraftStore.update(session, first.key, (draft) => ({
    ...draft,
    serverDraftId: 'server-first',
    status: 'synced',
  }));
  const reopened = openThread([serverDraft('server-first', 'parent')]);
  const reply = () => reopened.view.drafts.getDraftForMessage('parent');
  try {
    await vi.waitFor(() => expect(reply()?.db_id).toBe('server-first'));
    const attempt = await requestDiscard((await listLocalDrafts())[0]);
    await markDraftAttemptQueued(attempt);
    reopened.view.drafts.deleteDraftForMessage('parent');
    expect(reply()).toBeUndefined();
    await forgetLocalDraft('first');
    reopened.serve([]);

    const second = await saveLocalDraft({
      clientHandles: { draftId: 'second', threadId: 'thread' },
      draft: {
        subject: 'Re: Lunch',
        replying_to_id: 'parent',
        to: [{ email: 'someone@example.com' }],
        body_html: btoa('<p>Written in another tab</p>'),
      },
      attachments: [],
    });
    await vi.waitFor(() => expect(reply()?.db_id).toBe('second'));

    await localDraftStore.update(session, second.key, (draft) => ({
      ...draft,
      serverDraftId: 'server-second',
      status: 'synced',
    }));
    reopened.serve([
      serverDraft('server-second', 'parent', '2099-01-01T00:00:00Z'),
    ]);
    await vi.waitFor(() => expect(reply()?.db_id).toBe('server-second'));
    // A read from a lagging replica that still lists the discarded draft.
    reopened.serve([serverDraft('server-first', 'parent')]);
    expect(reply()?.db_id).toBe('server-second');
  } finally {
    reopened.dispose();
  }
});

it('keeps a reply discarded under its client id hidden when a read lists its server id, though its copy stays', async () => {
  // Without the draft queue a discard deletes on the server alone, so the
  // copy is neither marked as discarding nor forgotten.
  const session = await emailStorageSession();
  const copy = await saveLocalDraft({
    clientHandles: { draftId: 'handle', threadId: 'thread' },
    draft: {
      subject: 'Re: Lunch',
      replying_to_id: 'parent',
      to: [{ email: 'someone@example.com' }],
      body_html: btoa('<p>Not needed</p>'),
    },
    attachments: [],
  });
  const reopened = openThread([]);
  const reply = () => reopened.view.drafts.getDraftForMessage('parent');
  try {
    await vi.waitFor(() => expect(reply()?.db_id).toBe('handle'));
    await localDraftStore.update(session, copy.key, (draft) => ({
      ...draft,
      serverDraftId: 'server-draft',
      acknowledgedRevision: draft.revision,
      status: 'synced',
    }));
    await vi.waitFor(() =>
      expect(reopened.source.liveDrafts()).toContainEqual([
        'handle',
        'server-draft',
      ])
    );
    expect(reply()?.db_id).toBe('handle');
    reopened.view.drafts.deleteDraftForMessage('parent');
    expect(reply()).toBeUndefined();
    reopened.serve([serverDraft('server-draft', 'parent')]);
    expect(reply()).toBeUndefined();
  } finally {
    reopened.dispose();
  }
});

it('keeps showing the text another tab kept as a new draft when the discard is forgotten after it appears', async () => {
  const session = await emailStorageSession();
  const first = await saveLocalDraft({
    clientHandles: { draftId: 'first', threadId: 'thread' },
    draft: {
      subject: 'Re: Lunch',
      replying_to_id: 'parent',
      to: [{ email: 'someone@example.com' }],
      body_html: btoa('<p>Not needed</p>'),
    },
    attachments: [],
  });
  await localDraftStore.update(session, first.key, (draft) => ({
    ...draft,
    serverDraftId: 'server-first',
    acknowledgedRevision: draft.revision,
    status: 'synced',
  }));
  const reopened = openThread([serverDraft('server-first', 'parent')]);
  const reply = () => reopened.view.drafts.getDraftForMessage('parent');
  try {
    await vi.waitFor(() => expect(reply()?.db_id).toBe('server-first'));
    await markDraftAttemptQueued(
      await requestDiscard((await listLocalDrafts())[0])
    );
    // The other tab, typing when the discard landed, keeps its text.
    await saveLocalDraft({
      clientHandles: { draftId: 'kept', threadId: 'thread' },
      draft: {
        subject: 'Re: Lunch',
        replying_to_id: 'parent',
        to: [{ email: 'someone@example.com' }],
        body_html: btoa('<p>Kept by the other tab</p>'),
      },
      attachments: [],
    });
    await vi.waitFor(() => expect(reply()?.db_id).toBe('kept'));

    // The card's delete resolves only now.
    reopened.view.drafts.deleteDraftForMessage('parent', 'server-first');
    expect(reply()?.db_id).toBe('kept');
    await forgetLocalDraft('first');
    reopened.serve([
      serverDraft('server-first', 'parent'),
      serverDraft('server-kept', 'parent', '2099-01-01T00:00:00Z'),
    ]);
    const kept = (await listLocalDrafts()).find(
      (draft) => draft.draftId === 'kept'
    );
    await localDraftStore.update(session, kept!.key, (draft) => ({
      ...draft,
      serverDraftId: 'server-kept',
      acknowledgedRevision: draft.revision,
      status: 'synced',
    }));
    await vi.waitFor(() => expect(reply()?.db_id).toBe('server-kept'));
  } finally {
    reopened.dispose();
  }
});

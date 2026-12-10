import 'fake-indexeddb/auto';
import { File as NodeFile } from 'node:buffer';
import type { LocalDraft } from '@app/features/email-compose/core/local-draft';
import { createDraftPersistence } from '@app/features/email-compose/primitives/draft-persistence';
import { createDraftSession } from '@app/features/email-compose/primitives/draft-session';
import type { CacheHost } from '@graphql-cache/host/types';
import type {
  ClaimedMutation,
  MutationInspection,
} from '@graphql-cache/protocol';
import type { OperationResult } from '@urql/core';
import { IDBFactory } from 'fake-indexeddb';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const auth = vi.hoisted(() => ({
  user: { authenticated: true, id: 'owner' },
  // Whether this document fetched the identity, rather than restoring it.
  confirmed: true,
}));
const native = vi.hoisted(() => ({ active: false }));
vi.mock('@core/util/platform', () => ({ isTauri: () => native.active }));
const telemetry = vi.hoisted(() => ({
  track: vi.fn(),
  posthog: { captureException: vi.fn() },
}));
vi.mock('@app/lib/analytics', () => ({ analytics: telemetry }));
const stagedUpload = vi.hoisted(() =>
  vi.fn<() => { previewSrc: string; size: number } | undefined>()
);
vi.mock('../client', () => ({
  queryClient: {
    getQueryData: () => auth.user,
    getQueryState: () => ({ dataUpdatedAt: auth.confirmed ? Date.now() : 0 }),
  },
}));
vi.mock('@core/mobile/nativeStagedUpload', () => ({
  getNativeStagedUpload: stagedUpload,
}));
let runtime: typeof import('./local-drafts');

/** A discard of the revision `draft` holds, which must be recorded. */
async function requestDiscard(draft: LocalDraft, requestedBy?: string) {
  const attempt = await runtime.beginDraftAttempt(
    draft,
    'delete',
    undefined,
    requestedBy
  );
  if (!attempt) throw new Error('The discard was not recorded');
  return attempt;
}
/** A save the working copy accepts; it refuses one only while being discarded. */
const beginSave = async (
  draft: Parameters<typeof runtime.beginDraftAttempt>[0]
) => {
  const attempt = await runtime.beginDraftAttempt(draft, 'save');
  if (!attempt) throw new Error('The working copy is being discarded');
  return attempt;
};
const input = (subject = 'Draft') => ({
  draft: { subject },
  clientHandles: { draftId: 'local', threadId: 'thread' },
  attachments: [],
});
const queue: MutationInspection[] = [];
const host = {
  inspectMutations: async () => queue,
  currentStorageGeneration: async () => 'storage',
} as unknown as CacheHost;
const finishDiscard = async () => {};
const claimed = (
  metadata: ClaimedMutation['clientMetadata']
): ClaimedMutation => ({
  transactionId: 'tx',
  uuid: 'local',
  requiresConfirmation: false,
  leaseGeneration: 'lease',
  query: '',
  attemptCount: 0,
  serverFailureCount: 0,
  clientMetadata: metadata,
  operationName: 'SaveEmailDraft',
  superseded: false,
  variables: { input: { draftId: 'local' } },
});
const discard = (attempt: ClaimedMutation['clientMetadata']) => ({
  ...claimed(attempt),
  operationName: 'DeleteEmailDraft',
});
const success = {
  data: {
    saveEmailDraft: { draftId: 'server', thread: { id: 'server-thread' } },
  },
} as OperationResult;
const failure = {
  error: { graphQLErrors: [{ extensions: { code: 'INVALID' } }] },
} as unknown as OperationResult;

beforeEach(async () => {
  vi.resetModules();
  vi.stubGlobal('indexedDB', new IDBFactory());
  localStorage.clear();
  queue.length = 0;
  auth.user = { authenticated: true, id: 'owner' };
  auth.confirmed = true;
  stagedUpload.mockReset();
  native.active = false;
  telemetry.track.mockClear();
  telemetry.posthog.captureException.mockClear();
  runtime = await import('./local-drafts');
  await runtime.localDraftStore.clear();
});
afterEach(async () => {
  await runtime.localDraftStore.close();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('draft queue recovery', () => {
  it('finalizes the authored journal from a confirmed outcome whose cache snapshot is retired', async () => {
    const { createSessionGeneration } = await import(
      '@graphql-cache/session-generation'
    );
    const session = createSessionGeneration();
    const draft = await runtime.saveLocalDraft(input('Authored working copy'));
    const attempt = await beginSave(draft);
    await runtime.markDraftAttemptQueued(attempt);
    const captured = session.capture();
    await session.transition(async () => {});
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    expect(session.isCurrent(captured)).toBe(false);
    await lifecycle.onMutationAttemptResult!(claimed(attempt), success, false);
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .prepareMutationQueue!();
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'synced',
      revision: draft.revision,
      acknowledgedRevision: draft.revision,
      serverDraftId: 'server',
      serverThreadId: 'server-thread',
      content: { subject: 'Authored working copy' },
    });
  });
  it('preserves another device working copy when its pre-Undo server generation is rejected', async () => {
    const local = await runtime.saveLocalDraft({
      ...input('Offline edits from device B'),
      draft: { subject: 'Offline edits from device B', draft_generation: 0 },
    });
    const attempt = await runtime.beginDraftAttempt(local, 'save');
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .onMutationAttemptResult!(
      claimed(attempt),
      {
        error: {
          graphQLErrors: [{ extensions: { code: 'DRAFT_VERSION_CONFLICT' } }],
        },
      } as unknown as OperationResult,
      false
    );
    const retained = await runtime.readLocalDraft('local');
    expect(retained?.content.subject).toBe('Offline edits from device B');
    expect(retained?.status).toBe('failed');
    expect(retained?.generation).toBe(local.generation);
  });

  it('suppresses intermediate offline inbox moves once send owns the final snapshot', async () => {
    let local = await runtime.saveLocalDraft({
      ...input('Switch sender offline'),
      inboxId: 'inbox-a',
    });
    const moves: ClaimedMutation[] = [];
    for (const inboxId of ['inbox-b', 'inbox-c']) {
      local = await runtime.saveLocalDraft({
        ...input('Switch sender offline'),
        inboxId,
        expectedGeneration: local.generation,
        expectedRevision: local.revision,
      });
      moves.push({
        ...claimed(await runtime.beginDraftAttempt(local, 'save')),
        variables: { input: { draftId: 'local', linkId: inboxId } },
      });
    }
    await runtime.persistLocalEmailSend(
      {
        uuid: 'send',
        dispatchVersion: 2,
        phase: 'pending',
        locallyCancelled: false,
        metadata: {
          kind: 'email-send-v1',
          payload: {
            draft: {
              draftId: 'local',
              threadDbId: 'thread',
              senderLinkId: 'inbox-c',
              senderEmail: 'sender@example.test',
              subject: 'Frozen',
              optimisticBodyHtml: null,
            },
            workingCopy: local,
            input: {
              attempt: { attemptId: 'send', linkId: 'inbox-c' },
              message: { draftId: 'local', subject: 'Frozen' },
              attachmentIds: [],
              forwardedAttachmentIds: [],
            },
          },
        },
      },
      true
    );
    await runtime.forgetLocalDraft(local.key, local);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    for (const move of moves)
      expect(await lifecycle.beforeMutationAttempt!(move)).toBe(false);
    expect(await runtime.readLocalDraft('local')).toBeUndefined();
  });

  it('resumes newer send-time edits in a fresh generation without losing files or server aliases', async () => {
    vi.stubGlobal('File', NodeFile);
    const original = await runtime.saveLocalDraft(input('Approved send'));
    const stale = await runtime.beginDraftAttempt(original, 'save');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.onMutationAttemptResult!(claimed(stale), success, false);
    const file = new File(['Retain these bytes'], 'newer.txt', {
      type: 'text/plain',
    });
    const newer = await runtime.saveLocalDraft({
      draft: { db_id: 'server', subject: 'Newer edits' },
      attachments: [{ type: 'local', file }],
    });

    await runtime.resumeLocalDraft('server', original.generation);
    const resumed = (await runtime.readLocalDraft('local'))!;
    expect(resumed.generation).not.toBe(original.generation);
    expect(resumed).toMatchObject({
      revision: newer.revision,
      serverDraftId: 'server',
      content: { subject: 'Newer edits' },
    });
    await runtime.resumeLocalDraft('local', original.generation);
    expect((await runtime.readLocalDraft('server'))?.generation).toBe(
      resumed.generation
    );

    // An expired RPC can return this verdict after cancellation. Its old
    // generation must not delete the newer recovered content.
    await lifecycle.onMutationAttemptResult!(
      claimed(stale),
      {
        error: {
          graphQLErrors: [{ extensions: { code: 'DRAFT_ALREADY_SENT' } }],
        },
      } as unknown as OperationResult,
      false
    );
    expect(await runtime.readLocalDraft('server')).toEqual(resumed);
    const attachments = await runtime.restoreLocalAttachments(resumed);
    const recovered = attachments[0];
    expect(recovered.type).toBe('local');
    if (recovered.type !== 'local') throw new Error('Missing recovered file');
    expect(await recovered.file.text()).toBe('Retain these bytes');

    const saved = await runtime.saveLocalDraft({
      draft: { db_id: 'server', subject: 'Edited after cancellation' },
      attachments,
      expectedGeneration: resumed.generation,
      expectedRevision: resumed.revision,
    });
    expect(saved.generation).toBe(resumed.generation);
    expect(saved.revision).toBe(resumed.revision + 1);
    await expect(
      runtime.saveLocalDraft({
        ...input('Obsolete editor'),
        expectedGeneration: original.generation,
        expectedRevision: original.revision,
      })
    ).rejects.toThrow();
    expect((await runtime.readLocalDraft('server'))?.content.subject).toBe(
      'Edited after cancellation'
    );
  });
  it('syncs newer restored edits after atomic cancellation retires the send', async () => {
    const original = await runtime.saveLocalDraft(input('Original'));
    const stale = await runtime.beginDraftAttempt(original, 'save');
    const send = await runtime.persistLocalEmailSend(
      {
        uuid: 'send',
        dispatchVersion: 2,
        phase: 'pending',
        locallyCancelled: false,
        cancellationRequested: true,
        metadata: {
          kind: 'email-send-v1',
          payload: {
            draft: {
              draftId: 'local',
              threadDbId: 'thread',
              senderLinkId: 'inbox',
              senderEmail: 'sender@example.test',
              subject: 'Original',
              optimisticBodyHtml: null,
            },
            workingCopy: original,
            input: {
              attempt: { attemptId: 'send', linkId: 'inbox' },
              message: { draftId: 'local', subject: 'Original' },
              attachmentIds: [],
              forwardedAttachmentIds: [],
            },
          },
        },
      },
      true
    );
    const result = await runtime.localDraftStore.restoreSend(
      await runtime.emailStorageSession(),
      send.uuid
    );
    const edited = await runtime.saveLocalDraft(input('Newer edit'));
    const saving = await runtime.beginDraftAttempt(edited, 'save');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    expect(await lifecycle.beforeMutationAttempt!(claimed(stale))).toBe(false);
    expect(await lifecycle.beforeMutationAttempt!(claimed(saving))).toBe(true);
    await lifecycle.onMutationAttemptResult!(claimed(saving), success, false);
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      generation: result!.draft.generation,
      acknowledgedRevision: edited.revision,
      content: { subject: 'Newer edit' },
    });
  });
  it('does not resurrect or replay an obsolete draft save owned by a send', async () => {
    await runtime.persistLocalEmailSend(
      {
        uuid: 'send',
        dispatchVersion: 2,
        phase: 'pending',
        locallyCancelled: false,
        metadata: {
          kind: 'email-send-v1',
          payload: {
            draft: {
              draftId: 'local',
              threadDbId: 'thread',
              senderLinkId: 'inbox',
              senderEmail: 'sender@example.test',
              subject: 'Frozen',
              optimisticBodyHtml: null,
            },
            input: {
              attempt: { attemptId: 'send', linkId: 'inbox' },
              message: { draftId: 'local', subject: 'Frozen' },
              attachmentIds: [],
              forwardedAttachmentIds: [],
            },
          },
        },
      },
      true
    );
    const old: MutationInspection = {
      transactionId: 'old-save',
      uuid: 'local',
      operationName: 'SaveEmailDraft',
      query: 'mutation SaveEmailDraft { saveEmailDraft { draftId } }',
      superseded: false,
      variables: { input: { draftId: 'local', subject: 'Old' } },
      optimisticData: {},
    };
    queue.push(old);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.prepareMutationQueue!();
    expect(await runtime.readLocalDraft('local')).toBeUndefined();
    expect(
      await lifecycle.beforeMutationAttempt!({
        ...claimed(undefined),
        uuid: 'local',
      })
    ).toBe(false);
    expect(await runtime.readLocalDraft('local')).toBeUndefined();
  });
  it('does not fail a working copy whose save lost to its own send', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const saving = await runtime.beginDraftAttempt(draft, 'save');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.beforeMutationAttempt!(claimed(saving));
    // The send is approved while that save is on the wire.
    await runtime.persistLocalEmailSend(
      {
        uuid: 'send',
        dispatchVersion: 2,
        phase: 'pending',
        locallyCancelled: false,
        metadata: {
          kind: 'email-send-v1',
          payload: {
            draft: {
              draftId: 'local',
              threadDbId: 'thread',
              senderLinkId: 'inbox',
              senderEmail: 'sender@example.test',
              subject: 'Frozen',
              optimisticBodyHtml: null,
            },
            input: {
              attempt: { attemptId: 'send', linkId: 'inbox' },
              message: { draftId: 'local', subject: 'Frozen' },
              attachmentIds: [],
              forwardedAttachmentIds: [],
            },
          },
        },
      },
      true
    );
    await lifecycle.onMutationAttemptResult!(claimed(saving), failure, false);
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'queued',
      errorCode: undefined,
    });
  });
  it('reports caught storage failures and recovery with lifecycle context, without draft content', async () => {
    const error = new DOMException('Storage unavailable', 'UnknownError');
    vi.spyOn(IDBDatabase.prototype, 'transaction').mockImplementationOnce(
      () => {
        throw error;
      }
    );
    await expect(runtime.saveLocalDraft(input('Private content'))).rejects.toBe(
      error
    );
    const context = {
      storage: 'email-working-copies',
      visibility: document.visibilityState,
      online: navigator.onLine,
    };
    expect(telemetry.posthog.captureException).toHaveBeenCalledExactlyOnceWith(
      error,
      context
    );
    await runtime.saveLocalDraft(input('Private content'));
    expect(telemetry.track).toHaveBeenCalledExactlyOnceWith(
      'email_draft_storage_recovered',
      context
    );
  });
  it('rejects an old editor generation after discard and Undo reuse the server identity', async () => {
    const serverInput = (subject: string) => ({
      draft: { db_id: 'server', subject },
      attachments: [],
    });
    const original = await runtime.saveLocalDraft(serverInput('Original'));
    await runtime.forgetLocalDraft('server');
    await runtime.reviveLocalDraft('server');
    const revived = await runtime.saveLocalDraft(serverInput('Explicit undo'));
    expect(revived.revision).toBe(original.revision);
    expect(revived.generation).not.toBe(original.generation);

    await expect(
      runtime.saveLocalDraft({
        ...serverInput('Stale editor'),
        expectedRevision: original.revision,
        expectedGeneration: original.generation,
      })
    ).rejects.toThrow();
    expect(await runtime.readLocalDraft('server')).toMatchObject({
      generation: revived.generation,
      revision: revived.revision,
      content: { subject: 'Explicit undo' },
    });
    await expect(
      runtime.saveLocalDraft({
        ...serverInput('Edited after undo'),
        expectedRevision: revived.revision,
        expectedGeneration: revived.generation,
      })
    ).resolves.toMatchObject({
      generation: revived.generation,
      revision: revived.revision + 1,
      content: { subject: 'Edited after undo' },
    });
  });
  it('does not rebase an old editor snapshot onto a newer stored revision', async () => {
    const original = await runtime.saveLocalDraft(input('Original'));
    const latest = await runtime.saveLocalDraft(input('Other tab edited'));
    await expect(
      runtime.saveLocalDraft({
        ...input('Old editor snapshot'),
        expectedRevision: original.revision,
      })
    ).rejects.toThrow('changed while saving');
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      revision: latest.revision,
      content: { subject: 'Other tab edited' },
    });
  });
  it('refuses a first write from an editor that never opened the working copy', async () => {
    const editor = () =>
      createDraftPersistence({
        session: createDraftSession({
          draftId: 'server-draft',
          threadId: 'thread',
          persistence: 'committed',
        }),
        drafts: {
          saveDraft: vi.fn(),
          deleteDraft: vi.fn(),
          saveLocalDraft: runtime.saveLocalDraft,
        },
        attachments: { upload: vi.fn() },
        mintThreadHandle: false,
        onAlreadySent: vi.fn(),
      });
    // Both open the draft before either writes, so neither has a working copy.
    const first = editor();
    const second = editor();
    await first.saveLocally({
      draft: { subject: 'First editor text' },
      attachments: [],
      edit: 1,
    });

    await expect(
      second.saveLocally({
        draft: { subject: 'Second editor text' },
        attachments: [],
        edit: 1,
      })
    ).rejects.toThrow('changed while saving');
    expect(await runtime.readLocalDraft('server-draft')).toMatchObject({
      content: { subject: 'First editor text' },
    });
  });
  it('rejects an older snapshot whose file copy finishes after a newer save', async () => {
    await runtime.saveLocalDraft(input('Original'));
    const started = Promise.withResolvers<void>();
    const response = Promise.withResolvers<Response>();
    stagedUpload.mockReturnValueOnce({ previewSrc: '/staged-file', size: 5 });
    vi.stubGlobal(
      'fetch',
      vi.fn(() => {
        started.resolve();
        return response.promise;
      })
    );
    const older = runtime.saveLocalDraft({
      ...input('Older snapshot'),
      attachments: [{ type: 'local', file: new File(['hello'], 'note.txt') }],
    });
    const rejected = expect(older).rejects.toThrow('changed while saving');
    await started.promise;
    const newer = await runtime.saveLocalDraft(input('Newer snapshot'));
    response.resolve(new Response('hello'));
    await rejected;
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      revision: newer.revision,
      content: { subject: 'Newer snapshot' },
      attachments: [],
    });
  });
  it('wipes a discarded working copy and rejects stale saves through either identity', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const saving = await runtime.beginDraftAttempt(draft, 'save');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.onMutationAttemptResult!(claimed(saving), success, false);
    const saved = (await runtime.readLocalDraft('server'))!;
    const deleting = await requestDiscard(saved);
    await runtime.markDraftAttemptQueued(deleting);
    await lifecycle.onMutationAttemptResult!(
      claimed(deleting),
      { data: { deleteEmailDraft: { deleted: true } } } as OperationResult,
      false
    );
    expect(await runtime.listLocalDrafts()).toEqual([]);
    await expect(
      runtime.saveLocalDraft(input('Stale handle'))
    ).rejects.toThrow();
    await expect(
      runtime.saveLocalDraft({
        draft: { db_id: 'server', subject: 'Stale server identity' },
        attachments: [],
      })
    ).rejects.toThrow();
    expect(await runtime.listLocalDrafts()).toEqual([]);
    await runtime.reviveLocalDraft('server');
    await runtime.saveLocalDraft({
      draft: { db_id: 'server', subject: 'Explicit undo' },
      attachments: [],
    });
    expect((await runtime.readLocalDraft('server'))?.content.subject).toBe(
      'Explicit undo'
    );
  });
  it('keeps modern correlation in the queue without an ever-growing attempt journal', async () => {
    const draft = await runtime.saveLocalDraft(input());
    await runtime.beginDraftAttempt(draft, 'save');
    const owner = await runtime.localDraftStore.activate('owner');
    expect(await runtime.localDraftStore.attempts(owner)).toEqual([]);
  });
  it('does not mistake another tab’s live debounce for a lost save', async () => {
    await runtime.saveLocalDraft(input());
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .prepareMutationQueue!();
    expect((await runtime.readLocalDraft('local'))?.status).toBe('dirty');
  });
  it('does not reject an intent still crossing the local-to-queue admission gap', async () => {
    const draft = await runtime.saveLocalDraft(input());
    await runtime.beginDraftAttempt(draft, 'save');
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .prepareMutationQueue!();
    expect((await runtime.readLocalDraft('local'))?.status).toBe('dirty');
  });
  it('defers recovery without a session and reconciles once signed in', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const attempt = await beginSave(draft);
    await runtime.markDraftAttemptQueued(attempt);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    for (const user of [undefined, { authenticated: false, id: '' }]) {
      auth.user = user as never;
      await expect(lifecycle.prepareMutationQueue!()).resolves.toBe(false);
    }
    auth.user = { authenticated: true, id: 'owner' };
    expect((await runtime.readLocalDraft('local'))?.status).toBe('queued');
    await expect(lifecycle.prepareMutationQueue!()).resolves.toBeUndefined();
    expect((await runtime.readLocalDraft('local'))?.status).toBe('unconfirmed');
  });
  it('defers a queued draft without a session instead of rejecting it', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const attempt = await runtime.beginDraftAttempt(draft, 'save');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    for (const mutation of [claimed(attempt), claimed(undefined)]) {
      for (const user of [undefined, { authenticated: false, id: '' }]) {
        auth.user = user as never;
        await expect(lifecycle.beforeMutationAttempt!(mutation)).resolves.toBe(
          'defer'
        );
      }
    }
    auth.user = { authenticated: true, id: 'owner' };
    await expect(
      lifecycle.beforeMutationAttempt!(claimed(attempt))
    ).resolves.toBe(true);
  });
  it('marks an abandoned queued intent recoverable after restart', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const attempt = await beginSave(draft);
    await runtime.markDraftAttemptQueued(attempt);
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .prepareMutationQueue!();
    expect((await runtime.readLocalDraft('local'))?.status).toBe('unconfirmed');
  });
  it('does not let an old save overwrite a newer discard intent', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const saving = await runtime.beginDraftAttempt(draft, 'save');
    const deleting = await requestDiscard(draft);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.onMutationAttemptResult!(claimed(saving), success, false);
    expect(await lifecycle.beforeMutationAttempt!(discard(deleting))).toBe(
      true
    );
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'deleting',
      serverDraftId: 'server',
      acknowledgedRevision: draft.revision,
    });
  });
  it('keeps a draft listed and editable until the queue admits its discard', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft, 'composer');
    expect(await runtime.listLocalDrafts()).toMatchObject([
      { status: 'dirty', revision: draft.revision },
    ]);
    await runtime.saveLocalDraft({
      ...input('Edited while the discard waited'),
      writer: 'composer',
    });
    expect(
      await runtime.localDraftQueueLifecycle(host, finishDiscard)
        .beforeMutationAttempt!(discard(deleting))
    ).toBe(false);
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'dirty',
      content: { subject: 'Edited while the discard waited' },
    });
  });
  it('hands an admitted discard to the queue and removes the copy once it commits', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    expect(await lifecycle.beforeMutationAttempt!(discard(deleting))).toBe(
      true
    );
    expect((await runtime.readLocalDraft('local'))?.status).toBe('deleting');
    await expect(runtime.saveLocalDraft(input('Too late'))).rejects.toThrow();
    // A lease that expired is claimed and admitted again.
    expect(await lifecycle.beforeMutationAttempt!(discard(deleting))).toBe(
      true
    );
    await lifecycle.onMutationAttemptResult!(
      discard(deleting),
      { data: { deleteEmailDraft: { deleted: true } } } as OperationResult,
      false
    );
    expect(await runtime.listLocalDrafts()).toEqual([]);
  });
  it('keeps a discard when a save of the same revision arrives after it', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft);
    // A closed composer's last flush: no edit came after the discard.
    expect(await runtime.beginDraftAttempt(draft, 'save')).toBeUndefined();
    expect(
      await runtime.localDraftQueueLifecycle(host, finishDiscard)
        .beforeMutationAttempt!(discard(deleting))
    ).toBe(true);
    expect((await runtime.readLocalDraft('local'))?.status).toBe('deleting');
    expect(await runtime.beginDraftAttempt(draft, 'save')).toBeUndefined();
  });
  it('lets the composer that asked withdraw a discard the queue has not admitted by editing', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft, 'composer');
    const edited = await runtime.saveLocalDraft({
      ...input('Typed after discarding'),
      writer: 'composer',
      expectedGeneration: draft.generation,
      expectedRevision: draft.revision,
    });
    expect(await runtime.beginDraftAttempt(edited, 'save')).toBeDefined();
    expect(
      await runtime.localDraftQueueLifecycle(host, finishDiscard)
        .beforeMutationAttempt!(discard(deleting))
    ).toBe(false);
    expect((await runtime.readLocalDraft('local'))?.status).toBe('dirty');
  });
  it('holds a discard against any other composer: its edit is refused and the discard still goes through', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft, 'composer');
    await expect(
      runtime.saveLocalDraft({
        ...input('Typed in another tab'),
        writer: 'other composer',
        expectedGeneration: draft.generation,
        expectedRevision: draft.revision,
      })
    ).rejects.toMatchObject({ name: 'LocalDraftRemoved', discarding: true });
    expect(
      await runtime.localDraftQueueLifecycle(host, finishDiscard)
        .beforeMutationAttempt!(discard(deleting))
    ).toBe(true);
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'deleting',
      content: { subject: 'Draft' },
    });
  });
  it('holds a discard from the Drafts list or a card against every writer, named or not', async () => {
    const draft = await runtime.saveLocalDraft(input());
    await requestDiscard(draft);
    for (const writer of [undefined, 'composer'])
      await expect(
        runtime.saveLocalDraft({
          ...input('Typed elsewhere'),
          writer,
          expectedGeneration: draft.generation,
          expectedRevision: draft.revision,
        })
      ).rejects.toMatchObject({ name: 'LocalDraftRemoved', discarding: true });
  });
  it('joins a pending discard at the revision it was requested at, whatever the joining view showed', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const edited = await runtime.saveLocalDraft({
      ...input('Typed before discarding'),
      writer: 'composer',
      expectedGeneration: draft.generation,
      expectedRevision: draft.revision,
    });
    const requested = await requestDiscard(edited, 'composer');

    const joined = await runtime.beginDraftAttempt(draft, 'delete');
    expect(joined).toMatchObject({
      id: requested.id,
      revision: edited.revision,
    });
    expect(
      await runtime.localDraftQueueLifecycle(host, finishDiscard)
        .beforeMutationAttempt!(discard(joined!))
    ).toBe(true);
  });
  it('discards only the revision its view showed, never one another tab wrote past it', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const edited = await runtime.saveLocalDraft({
      ...input('Typed in another tab'),
      expectedGeneration: draft.generation,
      expectedRevision: draft.revision,
    });
    expect(await runtime.beginDraftAttempt(draft, 'delete')).toBeUndefined();
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      revision: edited.revision,
      status: 'dirty',
      deleteAttemptId: undefined,
    });
  });
  it('finishes on start-up a discard its tab closed before queuing', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const requested = await requestDiscard(draft);
    const finishing = vi.fn(async () => {});

    await runtime.localDraftQueueLifecycle(host, finishing)
      .prepareMutationQueue!();
    expect(finishing).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ key: draft.key, deleteAttemptId: requested.id })
    );

    // Already in the queue: the queue finishes it.
    finishing.mockClear();
    queue.push({ ...discard(requested), optimisticData: {} });
    await runtime.localDraftQueueLifecycle(host, finishing)
      .prepareMutationQueue!();
    expect(finishing).not.toHaveBeenCalled();
  });
  it('claims nothing for a replayed discard an edit withdrew meanwhile', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const requested = await requestDiscard(draft, 'composer');
    // The composer that asked edits between the replay's start and its claim.
    const edited = await runtime.saveLocalDraft({
      ...input('Typed after discarding'),
      writer: 'composer',
      expectedGeneration: draft.generation,
      expectedRevision: draft.revision,
    });

    expect(
      await runtime.beginDraftAttempt(edited, 'delete', requested.id)
    ).toBeUndefined();
    expect(
      await runtime.beginDraftAttempt(draft, 'delete', requested.id)
    ).toBeUndefined();
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'dirty',
      deleteAttemptId: undefined,
    });

    await runtime.forgetLocalDraft('local');
    expect(
      await runtime.beginDraftAttempt(edited, 'delete', requested.id)
    ).toBeUndefined();
  });
  it('joins a discard the queue already admitted instead of replacing it', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const first = await requestDiscard(draft);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    expect(await lifecycle.beforeMutationAttempt!(discard(first))).toBe(true);

    // Another tab's replay, or the tab that asked, discards it again.
    const deleting = await runtime.readLocalDraft('local');
    const again = await requestDiscard(deleting!);

    expect(again.id).toBe(first.id);
    expect(await lifecycle.beforeMutationAttempt!(discard(again))).toBe(true);
  });
  it('returns a discard an older build never enqueued to its editor', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const owner = await runtime.localDraftStore.activate('owner');
    await runtime.localDraftStore.update(owner, draft.key, (current) => ({
      ...current,
      latestAttemptId: 'interrupted-delete',
      status: 'deleting',
    }));
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .prepareMutationQueue!();
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'dirty',
      latestAttemptId: undefined,
    });
    await runtime.saveLocalDraft(input('Editable again'));
  });
  it('admits a queued discard an older build began', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft);
    const owner = await runtime.localDraftStore.activate('owner');
    await runtime.localDraftStore.update(owner, draft.key, (current) => ({
      ...current,
      deleteAttemptId: undefined,
      latestAttemptId: deleting.id,
      status: 'deleting',
    }));
    queue.push({ ...discard(deleting), optimisticData: {} });
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.prepareMutationQueue!();
    expect((await runtime.readLocalDraft('local'))?.status).toBe('deleting');
    expect(await lifecycle.beforeMutationAttempt!(discard(deleting))).toBe(
      true
    );
  });
  it('keeps a failure with a discard the queue could never admit', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft);
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .onMutationAttemptResult!(
      discard(deleting),
      {
        error: {
          graphQLErrors: [{ extensions: { code: 'LOCAL_RECOVERY_FAILED' } }],
        },
      } as unknown as OperationResult,
      false
    );
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'delete-failed',
      errorCode: 'LOCAL_RECOVERY_FAILED',
      deleteAttemptId: undefined,
    });
    // The copy stays editable, and a late replay cannot discard it.
    await runtime.saveLocalDraft(input('Kept'));
    expect(
      await runtime.localDraftQueueLifecycle(host, finishDiscard)
        .beforeMutationAttempt!(discard(deleting))
    ).toBe(false);
  });
  it('reports a rejected discard without draft content', async () => {
    // The module registry is reset per test; spy on the runtime's instance.
    const { Telemetry } = await import('@macro-inc/observability');
    const warn = vi.spyOn(Telemetry, 'warn').mockImplementation(() => {});
    const draft = await runtime.saveLocalDraft(input('Private subject'));
    const deleting = await requestDiscard(draft);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.beforeMutationAttempt!(discard(deleting));
    await lifecycle.onMutationAttemptResult!(discard(deleting), failure, false);
    expect((await runtime.readLocalDraft('local'))?.status).toBe(
      'delete-failed'
    );
    expect(warn.mock.calls).toEqual([
      [
        'email_draft.sync_failed',
        {
          'email_draft.draft_id': 'local',
          'email_draft.status': 'delete-failed',
          'email_draft.cause': 'attempt-rejected',
          'email_draft.error_code': 'INVALID',
        },
      ],
    ]);
  });
  it('keeps edits after an abandoned delete and refuses its late replay', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft);
    await runtime.abandonDraftDelete(deleting);
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    expect(await lifecycle.beforeMutationAttempt!(discard(deleting))).toBe(
      false
    );
    await runtime.saveLocalDraft(input('Kept edit'));
    expect(await lifecycle.beforeMutationAttempt!(discard(deleting))).toBe(
      false
    );
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'dirty',
      content: { subject: 'Kept edit' },
    });
  });
  it('leaves an admitted delete to the queue', async () => {
    const draft = await runtime.saveLocalDraft(input());
    const deleting = await requestDiscard(draft);
    await runtime.markDraftAttemptQueued(deleting);
    await runtime.abandonDraftDelete(deleting);
    expect((await runtime.readLocalDraft('local'))?.status).toBe('deleting');
  });
  it('does not acknowledge later edits or let an old result clear newer failure', async () => {
    const first = await runtime.saveLocalDraft(input('First'));
    const saving = await runtime.beginDraftAttempt(first, 'save');
    const second = await runtime.saveLocalDraft(input('Second'));
    const newer = await runtime.beginDraftAttempt(second, 'save');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.onMutationAttemptResult!(claimed(newer), failure, false);
    await lifecycle.onMutationAttemptResult!(claimed(saving), success, false);
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'failed',
      revision: second.revision,
      acknowledgedRevision: first.revision,
      content: { subject: 'Second' },
    });
  });
  it('preserves legacy attachment references and sender before replay', async () => {
    queue.push({
      transactionId: 'legacy',
      uuid: 'local',
      query: '',
      operationName: 'SaveEmailDraft',
      superseded: false,
      variables: {
        input: { draftId: 'local', threadDbId: 'thread', subject: 'Legacy' },
      },
      optimisticData: {
        saveEmailDraft: {
          draft: {
            from: { email: 'sender@example.com' },
            attachmentsDraft: [
              {
                id: 'attachment',
                fileName: 'report.pdf',
                contentType: 'application/pdf',
                size: 12,
                s3Key: 's3',
              },
            ],
            attachmentsForwarded: [
              {
                attachmentId: 'forwarded',
                filename: 'forward.txt',
                mimeType: 'text/plain',
                sizeBytes: 5,
              },
            ],
          },
        },
      },
    });
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.prepareMutationQueue!();
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      senderEmail: 'sender@example.com',
      attachments: [
        { type: 'remote', attachmentId: 'attachment', fileName: 'report.pdf' },
        { type: 'forwarded', attachmentId: 'forwarded' },
      ],
    });
    await lifecycle.onMutationAttemptResult!(
      { ...claimed(undefined), transactionId: 'legacy' },
      success,
      false
    );
    queue.length = 0;
    await runtime.localDraftQueueLifecycle(host, finishDiscard)
      .prepareMutationQueue!();
    expect(
      await runtime.localDraftStore.attempts(
        await runtime.localDraftStore.activate('owner')
      )
    ).toEqual([]);
  });
  it('rejects stale account and epoch readers without wiping existing content', async () => {
    await runtime.saveLocalDraft(input());
    auth.user = { authenticated: true, id: 'other-owner' };
    await expect(runtime.listLocalDrafts()).rejects.toThrow('no longer active');
    auth.user = { authenticated: true, id: 'owner' };
    expect(await runtime.listLocalDrafts()).toHaveLength(1);
    localStorage.setItem('email-working-copies:epoch', 'new-session');
    await expect(runtime.listLocalDrafts()).rejects.toThrow('no longer active');
  });
  it('lets a new document take over storage another account left without signing out', async () => {
    auth.user = { authenticated: true, id: 'other-owner' };
    await runtime.saveLocalDraft(input('Other account draft'));
    await runtime.localDraftStore.close();
    vi.resetModules();
    auth.user = { authenticated: true, id: 'owner' };
    runtime = await import('./local-drafts');
    expect(await runtime.listLocalDrafts()).toEqual([]);
    await runtime.saveLocalDraft(input('Owner draft'));
    expect(await runtime.listLocalDrafts()).toHaveLength(1);
  });
  it('does not take over for an identity this document only restored', async () => {
    const live = runtime;
    await live.saveLocalDraft(input('Live draft'));
    vi.resetModules();
    auth.user = { authenticated: true, id: 'previous-owner' };
    auth.confirmed = false;
    const restored = await import('./local-drafts');
    await expect(restored.listLocalDrafts()).rejects.toThrow(
      'no longer active'
    );
    auth.user = { authenticated: true, id: 'owner' };
    expect(
      (await live.listLocalDrafts()).map((draft) => draft.content.subject)
    ).toEqual(['Live draft']);
    await restored.localDraftStore.close();
  });
  it('fences a write captured before switching accounts away and back', async () => {
    const prior = await runtime.saveLocalDraft(input('Before switch'));
    const captured = await runtime.emailStorageSession();
    for (const id of ['other-owner', 'owner']) {
      vi.resetModules();
      auth.user = { authenticated: true, id };
      const page = await import('./local-drafts');
      await page.listLocalDrafts();
      await page.localDraftStore.close();
    }
    await expect(
      runtime.localDraftStore.save(captured, {
        ...prior,
        key: 'late',
        draftId: 'late',
        expectedRevision: 0,
      })
    ).rejects.toThrow('no longer active');
  });
  it('discards draft saves the previous account queued before a takeover', async () => {
    auth.user = { authenticated: true, id: 'other-owner' };
    await runtime.listLocalDrafts();
    queue.push({
      transactionId: 'previous',
      uuid: 'local',
      operationName: 'SaveEmailDraft',
      query: 'mutation SaveEmailDraft { saveEmailDraft { draftId } }',
      superseded: false,
      enqueuedAtMs: Date.now() - 1_000,
      variables: { input: { draftId: 'local', subject: 'Private' } },
      optimisticData: { saveEmailDraft: { draft: {} } },
    });
    await runtime.localDraftStore.close();
    vi.resetModules();
    auth.user = { authenticated: true, id: 'owner' };
    runtime = await import('./local-drafts');
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.prepareMutationQueue!();
    expect(await runtime.listLocalDrafts()).toEqual([]);
    expect(
      await lifecycle.beforeMutationAttempt!({
        ...claimed(undefined),
        transactionId: 'previous',
      })
    ).toBe(false);
  });
  it('tells a document when another tab ends its session', async () => {
    await runtime.saveLocalDraft(input());
    const ended = vi.fn();
    const stop = runtime.watchEmailStorageEnded('owner', ended);
    localStorage.setItem('email-working-copies:epoch', 'another-tab');
    window.dispatchEvent(
      new StorageEvent('storage', { key: 'email-working-copies:epoch' })
    );
    stop();
    expect(ended).toHaveBeenCalledOnce();
  });
  it('does not end a document that is signing itself out', async () => {
    await runtime.saveLocalDraft(input());
    const ended = vi.fn();
    const stop = runtime.watchEmailStorageEnded('owner', ended);
    await runtime.clearLocalDrafts();
    window.dispatchEvent(
      new StorageEvent('storage', { key: 'email-working-copies:epoch' })
    );
    stop();
    expect(ended).not.toHaveBeenCalled();
  });
  it('tells a document restored from the back/forward cache that its session ended', async () => {
    await runtime.saveLocalDraft(input());
    const ended = vi.fn();
    const stop = runtime.watchEmailStorageEnded('owner', ended);
    // The storage event fired while the document was cached.
    localStorage.setItem('email-working-copies:epoch', 'another-tab');
    window.dispatchEvent(
      new PageTransitionEvent('pageshow', { persisted: true })
    );
    stop();
    expect(ended).toHaveBeenCalledOnce();
  });
  it('tells a document when the signed-in account is no longer its own', async () => {
    await runtime.saveLocalDraft(input());
    const ended = vi.fn();
    runtime.watchEmailStorageEnded('other-owner', ended)();
    expect(ended).toHaveBeenCalledOnce();
  });
  it('does not write a takeover epoch over a sign-out that ran meanwhile', async () => {
    auth.user = { authenticated: true, id: 'other-owner' };
    await runtime.listLocalDrafts();
    await runtime.localDraftStore.close();
    vi.resetModules();
    auth.user = { authenticated: true, id: 'owner' };
    runtime = await import('./local-drafts');
    let signOut: Promise<void> | undefined;
    const put = IDBObjectStore.prototype.put;
    vi.spyOn(IDBObjectStore.prototype, 'put').mockImplementation(function (
      this: IDBObjectStore,
      value: unknown,
      key?: IDBValidKey
    ) {
      const request = put.call(this, value, key);
      // The sign-out starts after the takeover passed its checks.
      if (key === 'session' && !signOut) signOut = runtime.clearLocalDrafts();
      return request;
    });
    await expect(runtime.emailStorageSession()).rejects.toThrow(
      'no longer active'
    );
    const signedOutEpoch = localStorage.getItem('email-working-copies:epoch');
    await signOut;
    expect(localStorage.getItem('email-working-copies:epoch')).toBe(
      signedOutEpoch
    );
  });
  it('rejects delayed old-editor work after logout even if authentication changes', async () => {
    const prior = await runtime.saveLocalDraft(input());
    const owner = await runtime.localDraftStore.activate('owner');
    auth.user = { authenticated: false, id: '' };
    await runtime.clearLocalDrafts();
    auth.user = { authenticated: true, id: 'other-owner' };
    await expect(
      runtime.saveLocalDraft(input('Late old editor'))
    ).rejects.toThrow('no longer active');
    await expect(
      runtime.localDraftStore.save(owner, {
        ...prior,
        expectedRevision: prior.revision,
      })
    ).rejects.toThrow();
  });
  it('reconciles again after a recovery failure without mutation metadata', async () => {
    const lifecycle = runtime.localDraftQueueLifecycle(host, finishDiscard);
    await lifecycle.prepareMutationQueue!();
    const draft = await runtime.saveLocalDraft(input());
    const attempt = await beginSave(draft);
    await runtime.markDraftAttemptQueued(attempt);
    await lifecycle.onMutationAttemptResult!(
      claimed(undefined),
      {
        error: {
          graphQLErrors: [{ extensions: { code: 'LOCAL_RECOVERY_FAILED' } }],
        },
      } as unknown as OperationResult,
      false
    );
    await lifecycle.prepareMutationQueue!();
    expect(await runtime.readLocalDraft('local')).toMatchObject({
      status: 'unconfirmed',
      content: { subject: 'Draft' },
    });
  });
});

it.each(['web', 'native'] as const)(
  'serializes restored copies of one file and adopts an existing upload receipt: %s',
  async (platform) => {
    native.active = platform === 'native';
    const locks = new Map<string, Promise<unknown>>();
    const original = Object.getOwnPropertyDescriptor(navigator, 'locks');
    Object.defineProperty(navigator, 'locks', {
      configurable: true,
      value: {
        request: async (name: string, run: () => Promise<void>) => {
          const previous = locks.get(name) ?? Promise.resolve();
          const next = previous.then(run);
          locks.set(
            name,
            next.catch(() => {})
          );
          return await next;
        },
      },
    });
    if (native.active) Reflect.deleteProperty(navigator, 'locks');
    try {
      const file = new File(['upload'], 'audit.txt');
      const local = await runtime.saveLocalDraft({
        ...input(),
        attachments: [{ type: 'local', file }],
      });
      const restored = (await runtime.restoreLocalAttachments(local))[0];
      if (restored.type !== 'local') throw new Error('Expected local file');
      const pending = Promise.withResolvers<void>(),
        started = Promise.withResolvers<void>();
      const upload = vi.fn(async () => {
        started.resolve();
        await pending.promise;
        await runtime.recordLocalAttachment(
          'local',
          file,
          'uploaded',
          true,
          local.generation
        );
      });
      const first = runtime.withLocalAttachmentUpload('local', file, upload);
      await started.promise;
      const adopt = vi.fn(async (receipt) => {
        expect(receipt.uploaded).toBe(true);
        expect(receipt.attachmentId).toBe('uploaded');
      });
      const second = runtime.withLocalAttachmentUpload(
        'local',
        restored.file,
        adopt
      );
      expect(adopt).not.toHaveBeenCalled();
      pending.resolve();
      await Promise.all([first, second]);
      expect(upload).toHaveBeenCalledOnce();
      expect(adopt).toHaveBeenCalledOnce();
    } finally {
      if (original) Object.defineProperty(navigator, 'locks', original);
      else Reflect.deleteProperty(navigator, 'locks');
    }
  }
);

import { QUEUE_LEASE_MS } from '@graphql-cache/exchange/mutation-queue-runner';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { emailThreadPageVariables } from './graphql/thread-page-variables';
import { localDraftEntities } from './local-draft-entities';
import {
  createDraftSyncWorld,
  type DraftSyncWorld,
  type Fault,
} from './tests/draft-sync-world';

/**
 * Whole-client scenarios for composing, discarding and sending email. Each
 * drives a headless composer against a simulated server and checks two things:
 * the server ends up with what the user did, and the user was told about a
 * failure only when one needs their action.
 */

let world: DraftSyncWorld;
beforeEach(async () => {
  world = await createDraftSyncWorld();
});
afterEach(async () => {
  await world.dispose();
});

const localOf = async (draftId: string | undefined) =>
  draftId ? await world.page.drafts.readLocalDraft(draftId) : undefined;

/** Fail the first `times` requests for an operation on each draft. */
const failing =
  (operation: string, fault: Fault, times = 1) =>
  (request: { operation: string; nth: number }) =>
    request.operation === operation && request.nth <= times ? fault : undefined;

function expectQuiet() {
  expect(world.failures()).toEqual([]);
  expect(world.errors()).toEqual([]);
}

async function expectSynced(draftId: string, text: string) {
  expect(world.server.draft(draftId)?.body).toBe(text);
  const local = await localOf(draftId);
  expect(local?.status).toBe('synced');
  expect(local?.acknowledgedRevision).toBe(local?.revision);
  expect(world.queue.entries).toHaveLength(0);
}

describe('composing a draft', () => {
  it('saves what was typed without saying anything', async () => {
    const composer = world.page.compose();
    composer.type('Hello');
    await world.advance(2_000);

    await expectSynced(composer.draftId()!, 'Hello');
    expectQuiet();
  });

  it('keeps up with fast typing and ends on the last keystroke', async () => {
    const composer = world.page.compose();
    for (let length = 1; length <= 40; length++) {
      composer.type(
        'The quick brown fox jumps over the lazy dog'.slice(0, length)
      );
      await world.advance(120);
    }
    await world.advance(3_000);

    await expectSynced(
      composer.draftId()!,
      'The quick brown fox jumps over the lazy dog'.slice(0, 40)
    );
    expectQuiet();
  });

  it('keeps typing through a server that takes seconds to answer', async () => {
    world.server.state.latencyMs = 4_000;
    const composer = world.page.compose();
    composer.type('First');
    await world.advance(1_000);
    composer.type('First, then more');
    await world.advance(1_000);
    composer.type('First, then more, then the rest');
    await world.advance(20_000);

    await expectSynced(composer.draftId()!, 'First, then more, then the rest');
    expectQuiet();
  });

  it.each<[string, Fault, number]>([
    ['a dropped connection', { kind: 'network' }, 3],
    ['an unavailable server', { kind: 'http', status: 503 }, 3],
    ['a save whose answer was lost', { kind: 'lost' }, 2],
    ['a server fault', { kind: 'graphql', code: 'INTERNAL' }, 2],
    [
      'a server fault after the save was stored',
      { kind: 'graphql', code: 'INTERNAL', applied: true },
      2,
    ],
  ])('rides out %s without telling the user', async (_name, fault, times) => {
    world.server.state.fault = failing('SaveEmailDraft', fault, times);
    const composer = world.page.compose();
    composer.type('Survives');
    await world.advance(30_000);

    await expectSynced(composer.draftId()!, 'Survives');
    expect(
      world.server.requests.filter(
        (request) => request.operation === 'SaveEmailDraft'
      )
    ).toHaveLength(times + 1);
    expectQuiet();
  });

  it('rides out a server that is unavailable and then faults', async () => {
    world.server.state.fault = (request) => {
      if (request.operation !== 'SaveEmailDraft') return;
      if (request.nth <= 3) return { kind: 'http', status: 503 };
      if (request.nth <= 5) return { kind: 'graphql', code: 'INTERNAL' };
    };
    const composer = world.page.compose();
    composer.type('Flapping server');
    await world.advance(60_000);

    await expectSynced(composer.draftId()!, 'Flapping server');
    expectQuiet();
  });

  it('rides out slow device storage while the queue admits the save', async () => {
    const composer = world.page.compose();
    world.localStallMs = 2_500;
    composer.type('Slow disk');
    await world.advance(3_000);
    world.localStallMs = 0;
    await world.advance(10_000);

    await expectSynced(composer.draftId()!, 'Slow disk');
    expectQuiet();
  });

  it('reports a server that keeps faulting, and Retry recovers the draft', async () => {
    world.server.state.fault = failing(
      'SaveEmailDraft',
      { kind: 'graphql', code: 'INTERNAL' },
      3
    );
    const composer = world.page.compose();
    composer.type('Needs a retry');
    await world.advance(30_000);

    const draftId = composer.draftId()!;
    expect((await localOf(draftId))?.status).toBe('failed');
    expect(composer.banner()).toMatchObject({
      message: 'Draft could not be synced',
      failed: true,
      action: 'retry',
    });
    expect(
      world.failures().filter((event) => event.kind === 'sync-failed')
    ).toHaveLength(1);

    composer.retry();
    await world.advance(5_000);
    await expectSynced(draftId, 'Needs a retry');
    expect(composer.banner()).toBeUndefined();
  });

  it('stops resubmitting a save the server refused, and keeps the text', async () => {
    world.server.state.fault = failing(
      'SaveEmailDraft',
      { kind: 'graphql', code: 'INVALID' },
      1
    );
    const composer = world.page.compose();
    composer.type('Refused');
    await world.advance(3_000);
    composer.type('Refused, but still typing');
    await world.advance(10_000);

    const draftId = composer.draftId()!;
    const local = await localOf(draftId);
    expect(local?.status).toBe('failed');
    expect(local?.content.body_text).toBe('Refused, but still typing');
    expect(
      world.server.requests.filter(
        (request) => request.operation === 'SaveEmailDraft'
      )
    ).toHaveLength(1);
    expect(composer.banner()).toMatchObject({ failed: true, action: 'retry' });

    composer.retry();
    await world.advance(5_000);
    await expectSynced(draftId, 'Refused, but still typing');
    expect(composer.banner()).toBeUndefined();
  });

  it('shows only the quiet waiting notice while offline, then catches up', async () => {
    world.offline = true;
    world.server.state.fault = () => ({ kind: 'network' });
    const composer = world.page.compose();
    composer.type('Written on a plane');
    await world.advance(20_000);

    expect(composer.banner()).toMatchObject({
      message: 'Saved on this device; waiting to sync',
      failed: false,
    });
    expect(world.failures()).toEqual([]);

    world.offline = false;
    world.server.state.fault = undefined;
    await world.advance(90_000);
    await expectSynced(composer.draftId()!, 'Written on a plane');
    expect(composer.banner()).toBeUndefined();
    expectQuiet();
  });
});

describe('discarding a draft', () => {
  const requestsFor = (operation: string) =>
    world.server.requests.filter((request) => request.operation === operation);

  async function expectDiscarded(draftId: string) {
    expect(world.server.draft(draftId)).toBeUndefined();
    expect(await localOf(draftId)).toBeUndefined();
    expect(world.queue.entries).toHaveLength(0);
  }

  it('deletes a saved draft and says nothing, however long the server takes', async () => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;
    expect(world.server.draft(draftId)).toBeDefined();

    world.server.state.latencyMs = 8_000;
    const discarded = composer.discard();
    // Sampled while the delete is on the wire: the old false alarm fired here.
    for (let waited = 0; waited < 7_000; waited += 250) {
      await world.advance(250);
      expect(world.failures()).toEqual([]);
    }
    await world.settle(discarded);
    await world.advance(2_000);

    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('never creates a draft that was discarded before its first save', async () => {
    const composer = world.page.compose();
    composer.type('Changed my mind');
    await world.advance(100);
    const draftId = composer.draftId()!;
    await world.settle(composer.discard());
    await world.advance(10_000);

    await expectDiscarded(draftId);
    expect(requestsFor('SaveEmailDraft')).toHaveLength(0);
    expectQuiet();
  });

  it('leaves nothing behind when the discard overtakes a save on the wire', async () => {
    world.server.state.latencyMs = 3_000;
    const composer = world.page.compose();
    composer.type('Saving as I discard');
    await world.advance(1_000);
    const draftId = composer.draftId()!;
    expect(requestsFor('SaveEmailDraft')).toHaveLength(1);

    await world.settle(composer.discard());
    await world.advance(20_000);

    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('stays discarded when a closed composer still had a save to flush', async () => {
    // The first save is on the wire for two seconds and then dropped.
    world.server.state.latencyMs = 2_000;
    world.server.state.fault = failing('SaveEmailDraft', { kind: 'network' });
    const first = world.page.compose();
    first.type('Open in a thread');
    await world.advance(600);
    const draftId = first.draftId()!;
    // Leaving the thread flushes the last edit behind that save.
    first.type('Edited just before leaving');
    await world.advance(100);
    first.close();

    const reopened = await world.settle(world.page.reopen(draftId));
    await world.settle(reopened.discard());
    world.server.state.latencyMs = 20;
    await world.advance(60_000);

    await expectDiscarded(draftId);
    expect(world.server.drafts()).toHaveLength(0);
    expectQuiet();
  });

  it('replaces a save still waiting in the queue instead of sending it first', async () => {
    const other = world.page.compose();
    const composer = world.page.compose();
    composer.type('Kept for now');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    // Another draft's slow save holds the head of the queue.
    world.server.state.latencyMs = 6_000;
    other.type('Slow to save');
    await world.advance(1_000);
    composer.type('Never worth sending');
    await world.advance(1_000);
    await world.settle(composer.discard());
    expect(
      world.queue.entries.map((entry) => entry.args.operationName)
    ).toEqual(['SaveEmailDraft', 'DeleteEmailDraft']);

    world.server.state.latencyMs = 20;
    await world.advance(20_000);
    expect(world.server.draft(draftId)).toBeUndefined();
    expect(await localOf(draftId)).toBeUndefined();
    // The first save of each draft, and nothing after the discard.
    expect(requestsFor('SaveEmailDraft')).toHaveLength(2);
    expect(world.server.drafts()).toHaveLength(1);
    expectQuiet();
  });

  it.each<[string, Fault, number]>([
    ['a dropped connection', { kind: 'network' }, 3],
    ['an unavailable server', { kind: 'http', status: 503 }, 2],
    ['a delete whose answer was lost', { kind: 'lost' }, 1],
    ['a server fault', { kind: 'graphql', code: 'INTERNAL' }, 2],
  ])('rides out %s without telling the user', async (_name, fault, times) => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    world.server.state.fault = failing('DeleteEmailDraft', fault, times);
    await world.settle(composer.discard());
    await world.advance(30_000);

    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('deletes after reconnecting when the draft was discarded offline', async () => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    world.offline = true;
    world.server.state.fault = () => ({ kind: 'network' });
    await world.settle(composer.discard());
    await world.advance(30_000);
    expect(world.server.draft(draftId)).toBeDefined();
    expect(world.failures()).toEqual([]);

    world.offline = false;
    world.server.state.fault = undefined;
    await world.advance(90_000);
    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('finishes a discard that a reload interrupted', async () => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    world.server.state.latencyMs = 5_000;
    world.abandon(composer.discard());
    await world.advance(500);
    world.server.state.latencyMs = 20;
    await world.reload();
    // The old page's request holds the queue's lease until it expires.
    await world.advance(QUEUE_LEASE_MS + 60_000);

    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('sends an already-migrated legacy delete after a denial clear and restart', async () => {
    const composer = world.page.compose();
    composer.type('Discard after restart');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    // Admit the delete, then leave before the sender can finish reading its
    // local journal. The server has not received the delete yet.
    world.localStallMs = 20_000;
    world.abandon(composer.discard());
    await world.advance(500);
    expect(requestsFor('DeleteEmailDraft')).toHaveLength(0);
    expect(world.queue.entries).toHaveLength(1);
    const entry = world.queue.entries[0];
    expect(entry.args.operationName).toBe('DeleteEmailDraft');
    const { drafts } = world.page;
    const pending = await localOf(draftId);
    if (!pending?.deleteAttemptId) throw new Error('Delete was not requested');
    const local = await drafts.markDraftAttemptQueued({
      kind: 'email-draft',
      operation: 'delete',
      id: pending.deleteAttemptId,
      draftKey: pending.key,
      accountId: pending.accountId,
      generation: pending.generation,
      revision: pending.revision,
    });
    expect(local?.status).toBe('deleting');
    if (!local?.latestAttemptId) throw new Error('Delete was not admitted');
    const originalInput = structuredClone(entry.args.variables?.input);

    // An older queue entry has no client metadata. Its already-migrated
    // association lives in the separate working-copy journal instead.
    await drafts.localDraftStore.recordAttempt(
      await drafts.emailStorageSession(),
      {
        kind: 'email-draft',
        operation: 'delete',
        id: local.latestAttemptId,
        draftKey: local.key,
        accountId: local.accountId,
        generation: local.generation,
        revision: 0,
        transactionId: entry.transactionId,
        storageGeneration: world.queue.state.storageGeneration,
      }
    );
    entry.args.clientMetadata = undefined;
    // Denial removes copied content and restarts hydration; its command and
    // the independent draft journal survive under the same account.
    entry.args.data = {};
    world.queue.state.storageGeneration =
      '00000000-0000-4000-8000-000000000002';
    world.localStallMs = 0;
    await world.reload();
    await world.advance(QUEUE_LEASE_MS + 60_000);

    expect(requestsFor('DeleteEmailDraft')).toHaveLength(1);
    expect(requestsFor('DeleteEmailDraft')[0].input).toEqual(originalInput);
    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('finishes a discard that a reload interrupted before it reached the queue', async () => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    world.queue.state.readStallMs = 2_000;
    world.abandon(composer.discard());
    await world.advance(500);
    world.queue.state.readStallMs = 0;
    await world.reload();
    await world.advance(60_000);

    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('finishes a discard that a reload interrupted while a save was on the wire', async () => {
    world.server.state.latencyMs = 5_000;
    const composer = world.page.compose();
    composer.type('Still saving');
    await world.advance(1_000);
    const draftId = composer.draftId()!;
    expect(requestsFor('SaveEmailDraft')).toHaveLength(1);

    world.abandon(composer.discard());
    await world.advance(500);
    world.server.state.latencyMs = 20;
    await world.reload();
    await world.advance(QUEUE_LEASE_MS + 60_000);

    await expectDiscarded(draftId);
    expectQuiet();
  });

  it('gives a draft discarded during its first save no row of its own, before or after a reload', async () => {
    world.server.state.latencyMs = 5_000;
    const composer = world.page.compose();
    composer.type('Still saving');
    await world.advance(1_000);
    const draftId = composer.draftId()!;
    const listed = async () =>
      localDraftEntities(await world.page.drafts.listLocalDrafts());

    world.abandon(composer.discard());
    await world.advance(500);
    expect(await listed()).toEqual([]);
    world.server.state.latencyMs = 20;
    world.queue.state.refusedEnqueues = 1;
    await world.reload();
    await world.advance(5_000);
    expect(world.queue.state.refusedEnqueues).toBe(0);
    expect(await localOf(draftId)).toMatchObject({
      status: expect.not.stringMatching(/^(synced|deleting)$/),
      deleteAttemptId: expect.any(String),
    });
    expect(await listed()).toEqual([]);
    await world.reload();
    await world.advance(QUEUE_LEASE_MS + 60_000);

    await expectDiscarded(draftId);
  });

  it.each([1_000, 15_000])(
    'finishes a discard made while the cache never answered, its tab closed %i ms later',
    async (closedAfterMs) => {
      const composer = world.page.compose();
      composer.type('Not needed');
      await world.advance(2_000);
      const draftId = composer.draftId()!;

      world.queue.state.stalled = true;
      world.abandon(composer.discard());
      await world.advance(closedAfterMs);
      expect(requestsFor('DeleteEmailDraft')).toHaveLength(0);
      world.queue.state.stalled = false;
      await world.reload();
      await world.advance(60_000);

      await expectDiscarded(draftId);
    }
  );

  it('keeps a discard the next tab could not queue for the start after it', async () => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;
    world.queue.state.readStallMs = 2_000;
    world.abandon(composer.discard());
    await world.advance(500);
    world.queue.state.readStallMs = 0;

    world.queue.state.refusedEnqueues = 1;
    await world.reload();
    await world.advance(5_000);
    expect(world.queue.state.refusedEnqueues).toBe(0);
    await world.reload();
    await world.advance(60_000);

    await expectDiscarded(draftId);
  });

  it('offers Retry discard when the server refuses, and the retry deletes it', async () => {
    const composer = world.page.compose();
    composer.type('Not needed');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    world.server.state.fault = failing(
      'DeleteEmailDraft',
      { kind: 'graphql', code: 'INVALID' },
      1
    );
    await expect(world.settle(composer.discard())).rejects.toThrow();
    await world.advance(2_000);

    expect((await localOf(draftId))?.status).toBe('delete-failed');
    expect(composer.banner()).toMatchObject({
      failed: true,
      action: 'retry-discard',
    });

    composer.retry();
    await world.advance(5_000);
    await expectDiscarded(draftId);
  });

  it('starts a fresh draft when the user types again after discarding', async () => {
    const composer = world.page.compose();
    composer.type('First attempt');
    await world.advance(2_000);
    const first = composer.draftId()!;
    await world.settle(composer.discard());

    composer.type('Second attempt');
    await world.advance(3_000);
    const second = composer.draftId()!;

    expect(second).not.toBe(first);
    await expectSynced(second, 'Second attempt');
    expect(world.server.draft(first)).toBeUndefined();
    expect(world.server.drafts()).toHaveLength(1);
    expectQuiet();
  });
});

describe('reloading the page', () => {
  it('keeps text typed moments before the reload and syncs it once reopened', async () => {
    const composer = world.page.compose();
    composer.type('Typed just before the reload');
    await world.advance(100);
    const draftId = composer.draftId()!;
    expect(world.server.draft(draftId)).toBeUndefined();

    const page = await world.reload();
    const reopened = await world.settle(page.reopen(draftId));
    expect(reopened.text()).toBe('Typed just before the reload');
    reopened.type('Typed just before the reload, and after');
    await world.advance(5_000);

    await expectSynced(draftId, 'Typed just before the reload, and after');
    expectQuiet();
  });

  it('finishes a save that the reload interrupted, then syncs newer edits', async () => {
    world.server.state.latencyMs = 5_000;
    const composer = world.page.compose();
    composer.type('On the wire during the reload');
    await world.advance(1_000);
    const draftId = composer.draftId()!;

    world.server.state.latencyMs = 20;
    const page = await world.reload();
    const reopened = await world.settle(page.reopen(draftId));
    reopened.type('On the wire during the reload, then edited');
    await world.advance(QUEUE_LEASE_MS + 60_000);

    await expectSynced(draftId, 'On the wire during the reload, then edited');
    expect(world.server.drafts()).toHaveLength(1);
    expectQuiet();
  });

  it('replays a save queued offline after the app restarts online', async () => {
    world.offline = true;
    world.server.state.fault = () => ({ kind: 'network' });
    const composer = world.page.compose();
    composer.type('Queued offline');
    await world.advance(5_000);
    const draftId = composer.draftId()!;

    world.offline = false;
    world.server.state.fault = undefined;
    await world.reload();
    await world.advance(QUEUE_LEASE_MS + 60_000);

    await expectSynced(draftId, 'Queued offline');
    expectQuiet();
  });
});

describe('sending', () => {
  const sent = () => world.server.delivered.map((message) => message.body);

  it('delivers the message once and leaves no draft behind', async () => {
    const composer = world.page.compose();
    composer.type('Ship it');
    await world.advance(2_000);
    const draftId = composer.draftId()!;

    await world.settle(composer.send());
    await world.advance(30_000);

    expect(sent()).toEqual(['Ship it']);
    expect(world.server.drafts()).toHaveLength(0);
    expect(await localOf(draftId)).toBeUndefined();
    expect(await world.page.sends.readEmailSendIntents()).toEqual([]);
    expectQuiet();
  });

  describe('the delivered message in the cache', () => {
    const cachedDeliveries = () =>
      world.queue.writes.flatMap((write) =>
        write.operationName === 'EmailSendAttempt'
          ? [
              (
                write.data as {
                  user: { emailSendAttempt: { message: unknown } };
                }
              ).user.emailSendAttempt.message,
            ]
          : []
      );
    const journal = () => world.page.sends.readEmailSendIntents();
    async function untilDelivered() {
      for (let waited = 0; waited < 60_000; waited += 100) {
        const rows = await journal();
        if (
          rows.some(
            (row) => world.page.sends.settledSendAttempt(row)?.status === 'SENT'
          )
        )
          return;
        await world.advance(100);
      }
      throw new Error('The send was never delivered');
    }

    it('writes the delivered message over its draft before the send leaves the journal', async () => {
      const composer = world.page.compose();
      composer.type('Ship it');
      await world.advance(2_000);
      const serverId = world.server.row(composer.draftId()!)!.id;
      await world.settle(composer.send());
      await world.advance(30_000);

      expect(cachedDeliveries()).toEqual([
        expect.objectContaining({ id: serverId, isDraft: false, isSent: true }),
      ]);
      expect(await journal()).toEqual([]);
      expectQuiet();
    });

    it('keeps a delivered send in the journal until its message is in the cache', async () => {
      const release = world.queue.holdWrites('EmailSendAttempt');
      const composer = world.page.compose();
      composer.type('Kept until cached');
      await world.advance(2_000);
      await world.settle(composer.send());
      await untilDelivered();
      await world.advance(1_000);
      expect(cachedDeliveries()).toEqual([]);
      expect(await journal()).toHaveLength(1);

      release();
      await world.advance(1_000);

      expect(cachedDeliveries()).toHaveLength(1);
      expect(await journal()).toEqual([]);
      expectQuiet();
    });

    it('leaves a delivered send for the next page when its page closes before the cache has it', async () => {
      const release = world.queue.holdWrites('EmailSendAttempt');
      const composer = world.page.compose();
      composer.type('Sent, then closed');
      await world.advance(2_000);
      const serverId = world.server.row(composer.draftId()!)!.id;
      await world.settle(composer.send());
      await untilDelivered();
      await world.advance(1_000);
      expect(await journal()).toHaveLength(1);

      await world.reload();
      await world.advance(1_000);
      expect(await journal()).toHaveLength(1);

      release();
      await world.advance(2_000);

      expect(cachedDeliveries()).toEqual([
        expect.objectContaining({ id: serverId, isDraft: false }),
      ]);
      expect(await journal()).toEqual([]);
      expectQuiet();
    });

    it('retires a delivered send whose status read never answers', async () => {
      world.holdCacheStatusReads = true;
      const composer = world.page.compose();
      composer.type('Status read hangs');
      await world.advance(2_000);
      await world.settle(composer.send());
      await untilDelivered();
      await world.advance(10_000);

      expect(cachedDeliveries()).toEqual([]);
      expect(await journal()).toEqual([]);
      expectQuiet();
    });

    it('retires a delivered send whose cache write never lands', async () => {
      world.queue.holdWrites('EmailSendAttempt');
      const composer = world.page.compose();
      composer.type('Cache write hangs');
      await world.advance(2_000);
      await world.settle(composer.send());
      await untilDelivered();
      await world.advance(10_000);

      expect(cachedDeliveries()).toEqual([]);
      expect(await journal()).toEqual([]);
      expectQuiet();
    });

    describe('a reply sent before its draft reached the server', () => {
      // A cached thread page that never listed the reply's draft gains the
      // reply only from a read of the page itself, under the view's key.
      const cachedThreadPages = () =>
        world.queue.writes.flatMap((write) =>
          write.operationName === 'EmailThreadPage'
            ? [
                {
                  variables: write.variables,
                  messages: (
                    write.data as {
                      user: { emailThread: { messages: unknown[] } };
                    }
                  ).user.emailThread.messages,
                },
              ]
            : []
        );
      /** Delivers a message, then replies to it at once, before the reply's draft is saved. */
      async function replyAtOnce(text: string) {
        const first = world.page.compose();
        first.type('The message replied to');
        await world.advance(2_000);
        const original = await world.settle(first.send());
        await world.advance(30_000);
        expect(await journal()).toEqual([]);
        const target = world.server.row(original.draftId)!;
        const saves = () =>
          world.server.requests.filter(
            (request) => request.operation === 'SaveEmailDraft'
          ).length;
        const savedBefore = saves();
        const reply = world.page.compose({
          reply: { messageId: target.id, threadId: target.threadId },
        });
        reply.type(text);
        const sent = await world.settle(reply.send());
        expect(saves()).toBe(savedBefore);
        return {
          pagesBefore: cachedThreadPages().length,
          /** The thread view's first page, listing the reply as sent. */
          page: () => ({
            variables: emailThreadPageVariables(target.threadId),
            messages: [
              expect.objectContaining({
                id: world.server.row(sent.draftId)!.id,
                isDraft: false,
              }),
              expect.objectContaining({ id: target.id, isDraft: false }),
            ],
          }),
        };
      }

      it('lists the reply in its thread page before the send leaves the journal', async () => {
        const sent = await replyAtOnce('Quick reply');
        await world.advance(30_000);

        expect(cachedThreadPages().at(-1)).toEqual(sent.page());
        expect(await journal()).toEqual([]);
        expectQuiet();
      });

      it('keeps the send in the journal until its thread page is in the cache', async () => {
        const sent = await replyAtOnce('Kept until listed');
        const release = world.queue.holdWrites('EmailThreadPage');
        await untilDelivered();
        await world.advance(1_000);
        expect(cachedThreadPages()).toHaveLength(sent.pagesBefore);
        expect(await journal()).toHaveLength(1);

        release();
        await world.advance(1_000);

        expect(cachedThreadPages().slice(sent.pagesBefore)).toEqual([
          sent.page(),
        ]);
        expect(await journal()).toEqual([]);
        expectQuiet();
      });

      it('leaves the send for the next page when its page closes before the thread page is cached', async () => {
        const sent = await replyAtOnce('Sent, then closed');
        const release = world.queue.holdWrites('EmailThreadPage');
        await untilDelivered();
        await world.advance(1_000);

        await world.reload();
        await world.advance(1_000);
        expect(await journal()).toHaveLength(1);

        release();
        await world.advance(2_000);

        expect(cachedThreadPages()).toContainEqual(sent.page());
        expect(await journal()).toEqual([]);
        expectQuiet();
      });

      it('retires the send when its thread page write never lands', async () => {
        const sent = await replyAtOnce('Thread page hangs');
        world.queue.holdWrites('EmailThreadPage');
        await untilDelivered();
        await world.advance(10_000);

        expect(cachedThreadPages()).toHaveLength(sent.pagesBefore);
        expect(await journal()).toEqual([]);
        expectQuiet();
      });
    });
  });

  it('does not report a save that reaches the server after its own send', async () => {
    // The first save is dropped and its retry is slow, so the retry is still
    // on the wire when the send is accepted. The server then refuses it.
    world.server.state.fault = (request) => {
      if (request.operation !== 'SaveEmailDraft') return;
      if (request.nth === 1) return { kind: 'network' };
      if (request.nth === 2) return { kind: 'slow', ms: 3_000 };
    };
    const composer = world.page.compose();
    composer.type('Typed and sent at once');
    await world.advance(2_000);
    const draftId = composer.draftId()!;
    await world.settle(composer.send());
    await world.advance(60_000);

    expect(sent()).toEqual(['Typed and sent at once']);
    expect(
      world.server.requests.filter(
        (request) => request.operation === 'SaveEmailDraft'
      )
    ).toHaveLength(2);
    expect(world.server.drafts()).toHaveLength(0);
    expect(await localOf(draftId)).toBeUndefined();
    expect(world.queue.entries).toHaveLength(0);
    expectQuiet();
  });

  it('leaves no new draft when a save waiting behind a held one runs after the send', async () => {
    // A busy local cache holds the composer's save before the draft queue,
    // and the next edit's save waits behind it in the composer. Send goes
    // out meanwhile: the held save reaches the queue as the sent draft's,
    // and the one behind it must not become a new draft.
    const composer = world.page.compose();
    composer.type('Agenda');
    await world.advance(2_000);
    const draftId = composer.draftId()!;
    const release = composer.holdSaves();
    composer.type('Agenda for');
    await world.advance(600);
    composer.type('Agenda for Thursday');
    await world.advance(600);
    await world.settle(composer.send());
    release();
    await world.advance(30_000);

    expect(sent()).toEqual(['Agenda for Thursday']);
    expect(world.server.drafts()).toHaveLength(0);
    expect(await localOf(draftId)).toBeUndefined();
    expect(world.queue.entries).toHaveLength(0);
    expectQuiet();
  });

  it('drops a queued save once its draft has been sent', async () => {
    world.offline = true;
    world.server.state.fault = (request) =>
      request.operation === 'SaveEmailDraft' ? { kind: 'network' } : undefined;
    const composer = world.page.compose();
    composer.type('Saved offline, then sent');
    await world.advance(3_000);
    const draftId = composer.draftId()!;
    await world.settle(composer.send());
    world.offline = false;
    world.server.state.fault = undefined;
    await world.advance(120_000);

    expect(sent()).toEqual(['Saved offline, then sent']);
    expect(world.server.drafts()).toHaveLength(0);
    expect(await localOf(draftId)).toBeUndefined();
    expect(world.queue.entries).toHaveLength(0);
    expectQuiet();
  });

  it('keeps text typed after another device sent the draft as a new draft', async () => {
    const composer = world.page.compose();
    composer.type('Sent from another device');
    await world.advance(2_000);
    const draftId = composer.draftId()!;
    world.server.sendElsewhere(draftId);

    composer.type('Sent from another device, and more');
    await world.advance(30_000);

    expect(sent()).toEqual(['Sent from another device']);
    const keptId = composer.draftId()!;
    expect(world.server.row(keptId)?.id).not.toBe(
      world.server.row(draftId)?.id
    );
    await expectSynced(keptId, 'Sent from another device, and more');
    expect(
      world.events.flatMap((event) =>
        event.kind === 'notice' ? [event.message] : []
      )
    ).toEqual([
      'This scheduled email was sent. Your composer has been updated.',
      'This email was already sent. Your newer text was kept as a new draft and was not sent.',
    ]);
    expectQuiet();
  });

  it('sends a message that was never saved as a draft', async () => {
    const composer = world.page.compose();
    composer.type('Straight to send');
    await world.advance(50);
    await world.settle(composer.send());
    await world.advance(60_000);

    expect(sent()).toEqual(['Straight to send']);
    expect(world.server.drafts()).toHaveLength(0);
    expect(world.queue.entries).toHaveLength(0);
    expectQuiet();
  });

  it.each<[string, Fault, number]>([
    ['a dropped connection', { kind: 'network' }, 3],
    ['an unavailable server', { kind: 'http', status: 503 }, 2],
    ['an acceptance whose answer was lost', { kind: 'lost' }, 1],
  ])('delivers exactly once through %s', async (_name, fault, times) => {
    const composer = world.page.compose();
    composer.type('Exactly once');
    await world.advance(2_000);

    world.server.state.fault = failing('SendEmailMessage', fault, times);
    await world.settle(composer.send());
    await world.advance(120_000);

    expect(sent()).toEqual(['Exactly once']);
    expect(world.server.drafts()).toHaveLength(0);
    expectQuiet();
  });

  it('delivers a message sent offline once the connection returns', async () => {
    const composer = world.page.compose();
    composer.type('Sent from a tunnel');
    await world.advance(2_000);

    world.offline = true;
    world.server.state.fault = () => ({ kind: 'network' });
    await world.settle(composer.send());
    await world.advance(30_000);
    expect(sent()).toEqual([]);

    world.offline = false;
    world.server.state.fault = undefined;
    await world.advance(120_000);
    expect(sent()).toEqual(['Sent from a tunnel']);
    expectQuiet();
  });

  it('delivers once when the page reloads right after Send', async () => {
    const composer = world.page.compose();
    composer.type('Sent, then reloaded');
    await world.advance(2_000);

    await world.settle(composer.send());
    await world.reload();
    await world.advance(120_000);

    expect(sent()).toEqual(['Sent, then reloaded']);
    expect(world.server.drafts()).toHaveLength(0);
    expectQuiet();
  });

  it('restores the draft on Undo and saves further edits', async () => {
    world.server.state.deliveryMs = 10_000;
    const composer = world.page.compose();
    composer.type('Sent too soon');
    await world.advance(2_000);

    const { attemptId, draftId } = await world.settle(composer.send());
    await world.advance(1_000);
    await world.settle(world.page.undo(attemptId));
    await world.advance(15_000);
    expect(sent()).toEqual([]);

    const reopened = await world.settle(world.page.reopen(draftId));
    expect(reopened.text()).toBe('Sent too soon');
    reopened.type('Sent too soon, now fixed');
    await world.advance(5_000);

    await expectSynced(reopened.draftId()!, 'Sent too soon, now fixed');
    expectQuiet();
  });

  it('holds a reply to a message still being delivered, then delivers both in order', async () => {
    world.server.state.deliveryMs = 8_000;
    const first = world.page.compose();
    first.type('First message');
    await world.advance(2_000);
    const original = await world.settle(first.send());
    await world.advance(1_000);

    // The sent message shows in the thread at once; the user replies to it.
    const serverId = world.server.row(original.draftId)!;
    const reply = world.page.compose({
      reply: { messageId: serverId.id, threadId: serverId.threadId },
    });
    reply.type('Following up');
    await world.advance(2_000);
    await world.settle(reply.send());
    await world.advance(60_000);

    expect(sent()).toEqual(['First message', 'Following up']);
    expect(world.server.drafts()).toHaveLength(0);
    expectQuiet();
  });

  it('saves a reply draft once the message it answers is delivered', async () => {
    world.server.state.deliveryMs = 8_000;
    const first = world.page.compose();
    first.type('First message');
    await world.advance(2_000);
    const original = await world.settle(first.send());
    await world.advance(1_000);

    const serverId = world.server.row(original.draftId)!;
    const reply = world.page.compose({
      reply: { messageId: serverId.id, threadId: serverId.threadId },
    });
    reply.type('A reply I keep as a draft');
    await world.advance(3_000);
    // Refused if sent now: the server still holds the first message as a draft.
    expect(world.server.draft(reply.draftId()!)).toBeUndefined();

    await world.advance(30_000);
    await expectSynced(reply.draftId()!, 'A reply I keep as a draft');
    expectQuiet();
  });
});

import {
  notifyOptimisticMutationEnqueued,
  type OptimisticMutationEnqueued,
  optimisticContextOf,
  optimisticMutationContext,
  withOptimisticMutationDisposition,
} from '@graphql-cache/exchange/optimistic';
import type {
  EmailTrashRestoreSnapshot,
  MutationSettlement,
} from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import { trace } from '@opentelemetry/api';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import type { EmailTrashAcknowledgement } from '@service-storage/email-mailbox-effects-exchange';
import {
  emailTrashRereadLeftToRestore,
  withoutDeferredEmailDeletions,
} from '@service-storage/email-restore-deletions';
import {
  SetEmailThreadFolderStatesDocument,
  SoupUpdatesDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  type AnyVariables,
  createRequest,
  makeOperation,
  makeResult,
  type Operation,
  type OperationContext,
} from '@urql/core';
import { createSignal } from 'solid-js';
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';
import {
  emailTrashRestorePoint,
  setEmailMailboxFolderStates,
  showEmailUndo,
} from './mailbox-state';
import {
  EMAIL_TRASH_HOLD_MS,
  emailFolderWrite,
  emailRestoresKeptInInbox,
  emailTrashHoldsOf,
  holdEmailTrash,
  pendingEmailTrashKeys,
  restoredEmailKeys,
} from './trash-visibility';

type Answer = 'answer' | 'queued' | 'queued-later' | 'forward';

const mocks = vi.hoisted(() => ({
  readRecordsByKeys: vi.fn(),
  events: [] as string[],
  answers: { true: 'answer', false: 'answer' } as Record<string, Answer>,
  contexts: [] as Partial<OperationContext>[],
  /** Queues a write answered 'queued-later'. */
  enqueues: [] as (() => void)[],
  /** Holds the server's answer to a write the cache queued and sent. */
  answered: undefined as Promise<void> | undefined,
  /** Runs as each write is sent, before it is answered. */
  onSend: undefined as ((value: boolean) => void) | undefined,
  /** Reads every active list the cache cannot keep current again. */
  refresh: vi.fn(async () => {}),
  settled: new Set<(settlement: MutationSettlement) => void>(),
  generations: new Set<(change: { queue: string }) => void>(),
  acknowledged: new Set<(answer: EmailTrashAcknowledgement) => void>(),
  host: { disabled: false } as { disabled: boolean; paused?: boolean },
  /** The records mounted Mail lists render, by key. */
  shown: new Map<string, object>(),
  /** The cache generation this page holds. */
  epoch: 'epoch-1',
  /** Whether the page knows the cache owner's generation. */
  confirmed: true,
  session: 0,
  enqueueSnapshot: undefined as EmailTrashRestoreSnapshot | undefined,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ mutation }),
  getGraphqlCacheHost: () =>
    mocks.host.disabled
      ? undefined
      : Object.assign(mocks.host, {
          onMutationSettled: (
            listener: (settlement: MutationSettlement) => void
          ) => {
            mocks.settled.add(listener);
            return () => mocks.settled.delete(listener);
          },
          onCacheGenerationChanged: (
            listener: (change: { queue: string }) => void
          ) => {
            mocks.generations.add(listener);
            return () => mocks.generations.delete(listener);
          },
        }),
}));

vi.mock('@service-storage/email-mailbox-effects-exchange', () => ({
  onEmailTrashAcknowledged: (
    listener: (answer: EmailTrashAcknowledgement) => void
  ) => {
    mocks.acknowledged.add(listener);
    return () => mocks.acknowledged.delete(listener);
  },
}));

vi.mock('@app/lib/urql-solid/authorization', () => ({
  crmSnapshotAuthorization: () => ({ epoch: mocks.epoch, paused: false }),
}));

vi.mock('@graphql-cache/session-generation', () => ({
  cacheSessionGeneration: {
    isCurrent: () => true,
    confirmed: () => mocks.confirmed,
  },
}));

vi.mock('../auth/account-scope', () => ({
  queryAccountSession: () => mocks.session,
}));

vi.mock('@graphql-cache/exchange/record-selection', () => ({
  selectRecords: (document: unknown) => ({ document }),
  readRecordsByKeys: mocks.readRecordsByKeys,
}));

vi.mock('../soup/graphql/active-queries', async () => {
  const { pendingEmailTrashKeys } = await import('./trash-visibility');
  return {
    getActiveGraphqlSoupRevalidations: () => [],
    refreshActiveGraphqlSoupQueries: mocks.refresh,
    // A list stops rendering a row its Trash holds.
    shownGraphqlSoupRecord: (key: string) =>
      pendingEmailTrashKeys().has(key) ? undefined : mocks.shown.get(key),
  };
});

const exporter = new InMemorySpanExporter();
trace.setGlobalTracerProvider(
  new BasicTracerProvider({
    spanProcessors: [new SimpleSpanProcessor(exporter)],
  })
);
beforeAll(() =>
  Telemetry.init({
    serviceName: 'test',
    environment: 'test',
    enabled: async () => true,
  })
);
afterEach(() => {
  // End the restores a test left unanswered: their holds would reach the
  // next test.
  for (const listener of [...mocks.generations]) listener({ queue: 'reset' });
  mocks.shown.clear();
  mocks.epoch = 'epoch-1';
  mocks.confirmed = true;
  exporter.reset();
});

const BEFORE_TRASH = {
  __typename: 'GraphqlSoupEmailThread',
  id: 'one',
  inboxVisible: true,
  isSignal: true,
  latestInboundMessageTs: '2026-12-01T10:00:00Z',
  latestNonSpamMessageTs: '2026-12-01T10:00:00Z',
  latestOutboundMessageTs: null,
  mailAllPreview: { __typename: 'GraphqlMailPreviewMessage', id: 'message' },
  mailDraftPreview: null,
  mailSentPreview: null,
} as const;

// A thread without an outbound time is predicted without it.
const { latestOutboundMessageTs: _outbound, ...RESTORED } = BEFORE_TRASH;

/** The cache client: queues a predicted write and says so, then answers it,
 * reports it as queued behind another write (at once, or once the test
 * queues it), or sends it on as the network. */
function mutation(
  _document: unknown,
  variables: AnyVariables & {
    input: { threadIds: string[]; value: boolean };
  },
  context: Partial<OperationContext>
) {
  const { threadIds, value } = variables.input;
  mocks.contexts.push(context);
  mocks.events.push(`send ${value}`);
  mocks.onSend?.(value);
  const answer = mocks.answers[String(value)];
  const operation = {
    kind: 'mutation',
    key: mocks.contexts.length,
    query: SetEmailThreadFolderStatesDocument,
    variables,
    context,
  } as unknown as Operation;
  // A predicted write says so through its own context; the others through
  // the options the cache predicts them with.
  const enqueue = () => {
    (
      context.optimisticMutation as
        | { onEnqueued?: (enqueued: OptimisticMutationEnqueued) => void }
        | undefined
    )?.onEnqueued?.({
      transactionId: 'queued',
      emailTrashRestore: value ? mocks.enqueueSnapshot : undefined,
    });
    notifyOptimisticMutationEnqueued(operation, 'queued');
  };
  const queuedLater =
    answer === 'queued-later'
      ? new Promise<void>((resolve) =>
          mocks.enqueues.push(() => {
            enqueue();
            resolve();
          })
        )
      : undefined;
  if (answer === 'answer' || answer === 'queued') enqueue();
  const data = {
    setEmailThreadFolderStates: threadIds.map((threadId) => ({
      threadId,
      error: null,
      effect: null,
    })),
  };
  return {
    toPromise: async () => {
      await queuedLater;
      if (answer === 'answer') await mocks.answered;
      return answer === 'queued' || answer === 'queued-later'
        ? withOptimisticMutationDisposition(
            { operation, data: {}, stale: false, hasNext: false },
            { kind: 'queued', transactionId: 'queued' }
          )
        : { operation, data };
    },
  };
}

function sentPrediction(call: number) {
  return optimisticContextOf({ context: mocks.contexts[call] } as Operation);
}

function settle(settlement: MutationSettlement) {
  for (const listener of [...mocks.settled]) listener(settlement);
}

describe('setEmailMailboxFolderStates', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.events.length = 0;
    mocks.contexts.length = 0;
    mocks.answers.true = 'answer';
    mocks.answers.false = 'answer';
    mocks.host = { disabled: false };
    mocks.enqueueSnapshot = undefined;
    mocks.session = 0;
    emailTrashHoldsOf(['one', 'two'])(['one', 'two']);
    mocks.settled.clear();
    mocks.generations.clear();
    mocks.acknowledged.clear();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it.each([100, 200])(
    'uses the enqueue preimage before Undo dispatch with %i unrelated rows after a read timeout',
    async (accountSize) => {
      vi.useFakeTimers();
      const read = Promise.withResolvers<{ records: unknown[] }>();
      for (let index = 0; index < accountSize; index += 1) {
        const id = `unrelated-${index}`;
        mocks.shown.set(`GraphqlSoupEmailThread:${id}`, {
          ...BEFORE_TRASH,
          id,
        });
      }
      mocks.readRecordsByKeys.mockReturnValue(read.promise);
      mocks.answers.true = 'queued';
      mocks.answers.false = 'queued';
      mocks.enqueueSnapshot = {
        generation: mocks.epoch,
        records: [
          {
            recordKey: 'GraphqlSoupEmailThread:one',
            record: { ...BEFORE_TRASH, cacheProjection: null },
          },
        ],
      };
      const restorePoint = emailTrashRestorePoint();
      let dispatchedWithSnapshot = false;
      const trash = setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
        restorePoint,
        onDispatched: () => {
          dispatchedWithSnapshot = restorePoint.threads.has('one');
        },
      });
      await vi.advanceTimersByTimeAsync(250);
      await trash;
      expect(dispatchedWithSnapshot).toBe(true);
      expect(restorePoint.listed.size).toBe(0);
      expect(restorePoint.threads.size).toBe(1);
      expect(
        mocks.readRecordsByKeys.mock.calls.map(([, , keys]) => keys)
      ).toEqual([['GraphqlSoupEmailThread:one']]);
      // Neither unrelated cache updates nor a newer row value make a frozen
      // Undo snapshot subscribe to the account or overwrite its preimage.
      mocks.shown.set('GraphqlSoupEmailThread:unrelated-0', {
        ...BEFORE_TRASH,
        id: 'unrelated-0',
        inboxVisible: false,
      });
      mocks.shown.set('GraphqlSoupEmailThread:one', {
        ...BEFORE_TRASH,
        inboxVisible: false,
      });
      await setEmailMailboxFolderStates(['one'], 'TRASHED', false, {
        restorePoint,
        replaceTrash: true,
      });
      expect(sentPrediction(1)?.optimisticResponse).toMatchObject({
        setEmailThreadFolderStates: [{ threadId: 'one', effect: RESTORED }],
      });
      expect(pendingEmailTrashKeys().has('GraphqlSoupEmailThread:one')).toBe(
        false
      );
      // The old read arrives after Trash with already-trashed fields. It cannot
      // overwrite the snapshot delivered by enqueue.
      read.resolve({
        records: [{ record: { ...BEFORE_TRASH, inboxVisible: false } }],
      });
      await read.promise;
      expect(restorePoint.threads.get('one')?.inboxVisible).toBe(true);
      expect(mocks.readRecordsByKeys).toHaveBeenCalledOnce();
      expect(mocks.contexts).toHaveLength(2);
    }
  );

  it.each(['absent', 'stale', 'unconfirmed'] as const)(
    'keeps the safe Undo fallback with an %s enqueue snapshot',
    async (kind) => {
      mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
      mocks.answers.true = 'queued';
      mocks.answers.false = 'queued';
      mocks.confirmed = kind !== 'unconfirmed';
      mocks.enqueueSnapshot =
        kind === 'absent'
          ? undefined
          : {
              generation: kind === 'stale' ? 'previous-owner' : mocks.epoch,
              records: [
                {
                  recordKey: 'GraphqlSoupEmailThread:one',
                  record: { ...BEFORE_TRASH, cacheProjection: null },
                },
              ],
            };
      const restorePoint = emailTrashRestorePoint();
      await setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
        restorePoint,
      });
      await setEmailMailboxFolderStates(['one'], 'TRASHED', false, {
        restorePoint,
      });
      expect(sentPrediction(1)).toBeUndefined();
      expect(pendingEmailTrashKeys().has('GraphqlSoupEmailThread:one')).toBe(
        true
      );
    }
  );

  it('rejects an enqueue receipt returned after the account session changes', async () => {
    const sent = Promise.withResolvers<void>();
    mocks.onSend = () => sent.resolve();
    onTestFinished(() => {
      mocks.onSend = undefined;
    });
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    mocks.answers.true = 'queued-later';
    mocks.enqueueSnapshot = {
      generation: mocks.epoch,
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:one',
          record: { ...BEFORE_TRASH, cacheProjection: null },
        },
      ],
    };
    const restorePoint = emailTrashRestorePoint();
    const trash = setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint,
    });
    await sent.promise;
    expect(mocks.enqueues).toHaveLength(1);
    mocks.session += 1;
    mocks.enqueues.shift()!();
    await trash;
    expect(restorePoint.threads.size).toBe(0);
  });

  it('does not replace an original restore point with a later enqueue snapshot', async () => {
    mocks.readRecordsByKeys.mockResolvedValue({
      records: [
        { recordKey: 'GraphqlSoupEmailThread:one', record: BEFORE_TRASH },
      ],
    });
    mocks.enqueueSnapshot = {
      generation: mocks.epoch,
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:one',
          record: {
            ...BEFORE_TRASH,
            cacheProjection: null,
            inboxVisible: false,
          },
        },
      ],
    };
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint,
    });
    expect(restorePoint.threads.get('one')?.inboxVisible).toBe(true);
  });

  it('reads the threads before their Trash and predicts them back on Undo', async () => {
    let answerRead = (_records: unknown) => {};
    mocks.readRecordsByKeys.mockImplementation((_host, _selection, keys) => {
      mocks.events.push(`read ${keys.join(',')}`);
      return new Promise((resolve) => {
        answerRead = resolve;
      });
    });
    const restorePoint = emailTrashRestorePoint();

    const trashed = setEmailMailboxFolderStates(
      ['one', 'two'],
      'TRASHED',
      true,
      {
        restorePoint,
        onDispatched: () => mocks.events.push('dispatched'),
      }
    );
    await vi.waitFor(() => expect(mocks.events).toHaveLength(1));
    // Nothing is sent, nor said to be queued, until the threads are read.
    expect(mocks.events).toEqual([
      'read GraphqlSoupEmailThread:one,GraphqlSoupEmailThread:two',
    ]);
    answerRead({ records: [{ recordKey: 'one', record: BEFORE_TRASH }] });
    await trashed;
    expect(mocks.events.slice(1)).toEqual(['send true', 'dispatched']);

    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
      restorePoint,
    });
    expect(mocks.readRecordsByKeys).toHaveBeenCalledTimes(1);
    expect(sentPrediction(1)?.authorizationEpoch).toBe('epoch-1');
    expect(sentPrediction(1)?.optimisticResponse).toEqual({
      setEmailThreadFolderStates: [
        { threadId: 'one', error: null, effect: RESTORED },
        {
          threadId: 'two',
          error: null,
          effect: { __typename: 'GraphqlSoupEmailThread', id: 'two' },
        },
      ],
    });
  });

  it('sends the Trash at once with the threads a Mail list shows, as it shows them', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    mocks.readRecordsByKeys.mockImplementation(() => new Promise(() => {}));
    mocks.shown.set('GraphqlSoupEmailThread:one', {
      ...BEFORE_TRASH,
      cacheProjection: null,
      subject: 'Shown',
      // A list's preview selection has no `__typename`.
      mailAllPreview: { id: 'message', snippet: 'Shown' },
    });
    const restorePoint = emailTrashRestorePoint();

    const trashed = setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint,
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.events).toEqual(['send true']);
    await trashed;
    expect(mocks.readRecordsByKeys).not.toHaveBeenCalled();

    await setEmailMailboxFolderStates(['one'], 'TRASHED', false, {
      restorePoint,
    });
    expect(sentPrediction(1)?.optimisticResponse).toEqual({
      setEmailThreadFolderStates: [
        {
          threadId: 'one',
          error: null,
          effect: RESTORED,
        },
      ],
    });
  });

  it('reads from the cache only the threads no Mail list shows', async () => {
    mocks.shown.set('GraphqlSoupEmailThread:one', {
      ...BEFORE_TRASH,
      cacheProjection: null,
    });
    // A row without every restore field is read like one no list shows.
    const { isSignal: _isSignal, ...partial } = BEFORE_TRASH;
    mocks.shown.set('GraphqlSoupEmailThread:two', { ...partial, id: 'two' });
    mocks.readRecordsByKeys.mockImplementation(
      async (_host, _selection, keys: string[]) => {
        mocks.events.push(`read ${keys.join(',')}`);
        return {
          records: [
            {
              recordKey: 'GraphqlSoupEmailThread:two',
              record: { ...BEFORE_TRASH, id: 'two' },
            },
          ],
        };
      }
    );
    const restorePoint = emailTrashRestorePoint();

    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint,
    });
    expect(mocks.events).toEqual([
      'read GraphqlSoupEmailThread:two',
      'send true',
    ]);
    expect([...restorePoint.threads.keys()]).toEqual(['one', 'two']);
    const [span] = exporter
      .getFinishedSpans()
      .filter((finished) => finished.name === 'email.trash.restore_point');
    expect(span.attributes).toMatchObject({
      'email.thread_count': 2,
      'email.restore_point.from_list': 1,
      'email.restore_point.from_cache': 1,
      'email.restore_point.kept': 2,
      'email.restore_point.late': false,
    });
  });

  it('predicts no sort the Mail projection would read as cleared', async () => {
    const received = { ...BEFORE_TRASH, cacheProjection: 'received' };
    const archived = {
      ...BEFORE_TRASH,
      id: 'two',
      inboxVisible: false,
      latestInboundMessageTs: null,
      cacheProjection: 'archived',
    };
    const replied = {
      ...BEFORE_TRASH,
      id: 'three',
      latestOutboundMessageTs: '2026-12-01T11:00:00Z',
      cacheProjection: 'replied',
    };
    mocks.readRecordsByKeys.mockResolvedValue({
      records: [received, archived, replied].map((record) => ({
        recordKey: record.id,
        record,
      })),
    });
    const restorePoint = emailTrashRestorePoint();
    const ids = ['one', 'two', 'three'];
    await setEmailMailboxFolderStates(ids, 'TRASHED', true, { restorePoint });
    await setEmailMailboxFolderStates(ids, 'TRASHED', false, { restorePoint });

    const response = sentPrediction(1)?.optimisticResponse as
      | { setEmailThreadFolderStates: { effect: Record<string, unknown> }[] }
      | undefined;
    const effects = (response?.setEmailThreadFolderStates ?? []).map(
      ({ effect }) => effect
    );
    expect(effects).toHaveLength(3);
    expect(effects[0]).not.toHaveProperty('cacheProjection');
    expect(effects[0]).toHaveProperty('latestInboundMessageTs');
    expect(effects[1]).not.toHaveProperty('latestInboundMessageTs');
    expect(effects[1]).not.toHaveProperty('cacheProjection');
    expect(effects[2]).toMatchObject({
      cacheProjection: 'replied',
      latestOutboundMessageTs: '2026-12-01T11:00:00Z',
    });
  });

  it('never says a Trash is queued when the cache sends it straight on', async () => {
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    mocks.answers.true = 'forward';
    const onDispatched = vi.fn();

    await setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint: emailTrashRestorePoint(),
      onDispatched,
    });
    expect(onDispatched).not.toHaveBeenCalled();
  });

  it('never says a Trash is queued when its cache retires while it is read', async () => {
    // A replacement takes over; the retired one's exchange still announces
    // the write, then sends it on.
    mocks.readRecordsByKeys.mockImplementation(async () => {
      mocks.host.disabled = true;
      mocks.host = { disabled: false };
      return { records: [] };
    });
    const onDispatched = vi.fn();

    await setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint: emailTrashRestorePoint(),
      onDispatched,
    });
    expect(mocks.events).toEqual(['send true']);
    expect(onDispatched).not.toHaveBeenCalled();
  });

  it('reads only the threads it trashes, a batch at a time', async () => {
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    const ids = Array.from({ length: 40 }, (_, index) => `thread-${index}`);

    await setEmailMailboxFolderStates(ids, 'TRASHED', true, {
      restorePoint: emailTrashRestorePoint(),
    });
    expect(
      mocks.readRecordsByKeys.mock.calls.map(([, , keys]) => keys.length)
    ).toEqual([32, 8]);
  });

  it('queues every batch of a large Trash before the server answers the first', async () => {
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    let answer = () => {};
    mocks.answered = new Promise<void>((resolve) => {
      answer = resolve;
    });
    const ids = Array.from({ length: 70 }, (_, index) => `thread-${index}`);
    onTestFinished(() => {
      mocks.answered = undefined;
      emailTrashHoldsOf(ids)(ids);
    });
    const lastQueued = Promise.withResolvers<void>();

    const trashed = setEmailMailboxFolderStates(ids, 'TRASHED', true, {
      restorePoint: emailTrashRestorePoint(),
      onDispatched: lastQueued.resolve,
    });
    await lastQueued.promise;
    expect(mocks.events).toEqual(['send true', 'send true', 'send true']);

    answer();
    const outcomes = await trashed;
    expect(outcomes).toHaveLength(70);
    expect(outcomes.every(({ status }) => status === 'fulfilled')).toBe(true);
  });

  it('reads, batch by batch, only the threads no Mail list shows', async () => {
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    const ids = Array.from({ length: 40 }, (_, index) => `shown-${index}`);
    for (const id of ids)
      if (id !== 'shown-7' && id !== 'shown-33')
        mocks.shown.set(`GraphqlSoupEmailThread:${id}`, {
          ...BEFORE_TRASH,
          id,
          cacheProjection: null,
        });
    const restorePoint = emailTrashRestorePoint();

    await setEmailMailboxFolderStates(ids, 'TRASHED', true, { restorePoint });
    expect(
      mocks.readRecordsByKeys.mock.calls.map(([, , keys]) => keys)
    ).toEqual([
      ['GraphqlSoupEmailThread:shown-7'],
      ['GraphqlSoupEmailThread:shown-33'],
    ]);
    expect(restorePoint.threads.size).toBe(38);
  });

  it('sends a Trash without what it could not read in time, and a plain restore', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let answerRead = (_records: unknown) => {};
    mocks.readRecordsByKeys.mockImplementation(
      () =>
        new Promise((resolve) => {
          answerRead = resolve;
        })
    );
    const restorePoint = emailTrashRestorePoint();

    const trashed = setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint,
    });
    await vi.advanceTimersByTimeAsync(250);
    expect(await trashed).toEqual([{ status: 'fulfilled', value: undefined }]);
    // An answer after the Trash went out may already hold its prediction.
    answerRead({ records: [{ recordKey: 'one', record: BEFORE_TRASH }] });
    await Promise.resolve();
    expect(restorePoint.threads.size).toBe(0);

    await setEmailMailboxFolderStates(['one'], 'TRASHED', false, {
      restorePoint,
    });
    expect(sentPrediction(1)).toBeUndefined();
    expect(mocks.contexts[1].optimisticMutation).toMatchObject({
      revalidations: [],
    });
  });

  it('reports a restore the queue admitted when the server refuses it later', async () => {
    mocks.answers.false = 'queued';
    const onRestoreRefused = vi.fn();
    const onQueuedRestore = vi.fn<(settled: Promise<boolean>) => void>();
    const restore = () =>
      setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
        onRestoreRefused,
        onQueuedRestore,
      });
    const uuid = (call: number) =>
      (mocks.contexts[call].optimisticMutation as { uuid: string }).uuid;

    // Admission is the caller's receipt.
    expect(await restore()).toEqual([
      { status: 'fulfilled', value: undefined },
      { status: 'fulfilled', value: undefined },
    ]);
    const observed = vi.fn();
    const firstReplay = onQueuedRestore.mock.calls[0][0].then(observed);
    await Promise.resolve();
    expect(observed).not.toHaveBeenCalled();
    settle({
      mutationUuid: uuid(0),
      transactionId: 'queued',
      status: 'permanently-failed',
      error: 'refused',
    });
    await firstReplay;
    expect(observed).toHaveBeenCalledWith(false);
    expect(onRestoreRefused).toHaveBeenCalledTimes(1);

    // The answer accepts one thread of two.
    await restore();
    for (const listener of [...mocks.acknowledged])
      listener({ mutationUuid: uuid(1), threadIds: ['one'] });
    settle({
      mutationUuid: uuid(1),
      transactionId: 'queued',
      status: 'committed',
    });
    await expect(onQueuedRestore.mock.calls[1][0]).resolves.toBe(false);
    expect(onRestoreRefused).toHaveBeenCalledTimes(2);

    await restore();
    settle({
      mutationUuid: uuid(2),
      transactionId: 'queued',
      status: 'committed',
    });
    await expect(onQueuedRestore.mock.calls[2][0]).resolves.toBe(true);
    expect(onRestoreRefused).toHaveBeenCalledTimes(2);
    expect(mocks.settled.size).toBe(0);
  });

  it('keeps waiting through a cache pause and ends the wait on retirement', async () => {
    const [cache, setCache] = createSignal<'active' | 'paused' | 'retired'>(
      'active'
    );
    mocks.host = {
      get disabled() {
        return cache() !== 'active';
      },
      get paused() {
        return cache() === 'paused';
      },
    };
    mocks.answers.false = 'queued';
    const onQueuedRestore = vi.fn<(settled: Promise<boolean>) => void>();
    const restore = () =>
      setEmailMailboxFolderStates(['one'], 'TRASHED', false, {
        onQueuedRestore,
      });

    await restore();
    const first = onQueuedRestore.mock.calls[0][0];
    const observed = vi.fn();
    const observation = first.then(observed);
    setCache('paused');
    await Promise.resolve();
    expect(observed).not.toHaveBeenCalled();
    setCache('active');
    settle({
      mutationUuid: (mocks.contexts[0].optimisticMutation as { uuid: string })
        .uuid,
      transactionId: 'queued',
      status: 'committed',
    });
    await observation;
    expect(observed).toHaveBeenCalledWith(true);

    await restore();
    const listenersBeforeRetirement = mocks.acknowledged.size;
    setCache('retired');
    await expect(onQueuedRestore.mock.calls[1][0]).resolves.toBe(false);
    expect(mocks.acknowledged.size).toBeLessThan(listenersBeforeRetirement);
  });
});

describe('Undo of a thread the cache could not read before its Trash', () => {
  const held = (id: string) =>
    pendingEmailTrashKeys().has(`GraphqlSoupEmailThread:${id}`);
  // A predicted restore carries its uuid with its prediction.
  const uuid = (call: number) =>
    sentPrediction(call)?.uuid ??
    (mocks.contexts[call].optimisticMutation as { uuid: string }).uuid;

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.contexts.length = 0;
    mocks.enqueues.length = 0;
    mocks.answers.true = 'answer';
    mocks.answers.false = 'queued';
    mocks.host = { disabled: false };
    emailTrashHoldsOf(['one', 'two'])(['one', 'two']);
    mocks.settled.clear();
    mocks.generations.clear();
    mocks.acknowledged.clear();
    // Only 'one' was in the cache when the Trash read it.
    mocks.readRecordsByKeys.mockResolvedValue({
      records: [{ recordKey: 'one', record: BEFORE_TRASH }],
    });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  async function trashThenUndo() {
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint,
    });
    expect(held('one') && held('two')).toBe(true);
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
      restorePoint,
    });
  }

  it('shows the thread it predicts at once and keeps the other hidden until its restore is answered', async () => {
    await trashThenUndo();
    expect(held('one')).toBe(false);
    expect(held('two')).toBe(true);
    expect(emailRestoresKeptInInbox()).toEqual(new Set(['one']));

    settle({
      mutationUuid: uuid(1),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(held('two')).toBe(false);
    expect(emailRestoresKeptInInbox()).toEqual(new Set());
  });

  it('keeps hiding the thread it predicts until that prediction is in the queue', async () => {
    mocks.answers.false = 'queued-later';
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint,
    });
    const undone = setEmailMailboxFolderStates(
      ['one', 'two'],
      'TRASHED',
      false,
      { restorePoint }
    );
    await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(1));
    // A list evaluation made now still has the Trash's own prediction.
    expect(held('one')).toBe(true);
    mocks.enqueues[0]();
    expect(held('one')).toBe(false);
    await undone;
    expect(held('two')).toBe(true);
  });

  it('shows at Undo a thread a list showed from the cache whose Trash the cache has not queued, and holds it for the restore', async () => {
    mocks.enqueues.length = 0;
    mocks.answers.true = 'queued-later';
    mocks.shown.set('GraphqlSoupEmailThread:early', {
      ...BEFORE_TRASH,
      cacheProjection: null,
      id: 'early',
    });
    const restorePoint = emailTrashRestorePoint();
    const trashed = setEmailMailboxFolderStates(['early'], 'TRASHED', true, {
      restorePoint,
    });
    await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(1));
    expect(held('early')).toBe(true);

    const stopShowing = showEmailUndo(restorePoint, ['early']);
    // The cache's lists still have it: nothing hides it any longer.
    expect(held('early')).toBe(false);
    expect(restoredEmailKeys().has('GraphqlSoupEmailThread:early')).toBe(true);
    mocks.enqueues[0]();
    await trashed;
    stopShowing();
    expect(restoredEmailKeys().has('GraphqlSoupEmailThread:early')).toBe(false);
  });

  it('keeps hiding at Undo a thread no list showed from the cache, though its Trash is not queued yet', async () => {
    mocks.enqueues.length = 0;
    mocks.answers.true = 'queued-later';
    // The cache holds it, so its restore can predict it back.
    mocks.readRecordsByKeys.mockResolvedValue({
      records: [
        { recordKey: 'early', record: { ...BEFORE_TRASH, id: 'early' } },
      ],
    });
    const restorePoint = emailTrashRestorePoint();
    const trashed = setEmailMailboxFolderStates(['early'], 'TRASHED', true, {
      restorePoint,
    });
    await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(1));

    const stopShowing = showEmailUndo(restorePoint, ['early']);
    // A server page may list it, but the Trash's prediction would take it
    // away again once queued: the restore shows it.
    expect(held('early')).toBe(true);
    mocks.enqueues[0]();
    await trashed;
    stopShowing();
    emailTrashHoldsOf(['early'])(['early']);
  });

  // The cache's queue drops a prediction stamped with any generation but the
  // owner's: one read under a generation the page no longer holds, as when
  // the owner's generation was confirmed after the Trash began, or before
  // the page knows the owner's, which confirming it may still change.
  const unpredictable = [
    {
      when: 'under a cache generation the page no longer holds',
      stale: () => {
        mocks.epoch = 'epoch-2';
      },
    },
    {
      when: "before the cache owner's generation is confirmed",
      stale: () => {
        mocks.confirmed = false;
      },
    },
  ];

  it.each(unpredictable)(
    'keeps hiding at Undo a thread a list showed $when',
    async ({ stale }) => {
      mocks.enqueues.length = 0;
      mocks.answers.true = 'queued-later';
      mocks.shown.set('GraphqlSoupEmailThread:early', {
        ...BEFORE_TRASH,
        cacheProjection: null,
        id: 'early',
      });
      const restorePoint = emailTrashRestorePoint();
      const trashed = setEmailMailboxFolderStates(['early'], 'TRASHED', true, {
        restorePoint,
      });
      await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(1));
      stale();

      const stopShowing = showEmailUndo(restorePoint, ['early']);
      // Its restore cannot predict it back: the Trash's prediction would take
      // it out of the cache's lists once queued.
      expect(held('early')).toBe(true);
      mocks.enqueues[0]();
      await trashed;
      stopShowing();
      emailTrashHoldsOf(['early'])(['early']);
    }
  );

  it.each(unpredictable)(
    'predicts nothing back from a restore point read $when',
    async ({ stale }) => {
      const restorePoint = emailTrashRestorePoint();
      await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
        restorePoint,
      });
      stale();
      await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
        restorePoint,
      });
      expect(sentPrediction(1)).toBeUndefined();
      expect(held('one') && held('two')).toBe(true);

      settle({
        mutationUuid: uuid(1),
        transactionId: 'queued',
        status: 'committed',
      });
      expect(held('one') || held('two')).toBe(false);
    }
  );

  it('counts a thread as in the inbox until its restore is answered when its Trash is queued after the Undo', async () => {
    mocks.enqueues.length = 0;
    mocks.answers.true = 'queued-later';
    // A Mail list showed 'one' from the cache, in the inbox; nothing says
    // where 'two' goes back to.
    mocks.shown.set('GraphqlSoupEmailThread:one', {
      ...BEFORE_TRASH,
      cacheProjection: null,
      id: 'one',
    });
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    const restorePoint = emailTrashRestorePoint();
    const trashed = setEmailMailboxFolderStates(
      ['one', 'two'],
      'TRASHED',
      true,
      { restorePoint }
    );
    await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(1));

    const stopShowing = showEmailUndo(restorePoint, ['one', 'two']);
    // The Undo shows 'one' again at once.
    expect(held('one')).toBe(false);
    expect(emailRestoresKeptInInbox()).toEqual(new Set(['one']));
    // The Trash is queued now, and its prediction says the thread left.
    mocks.enqueues[0]();
    await trashed;
    expect(emailRestoresKeptInInbox()).toEqual(new Set(['one']));
    stopShowing();
    expect(emailRestoresKeptInInbox()).toEqual(new Set());
  });

  it('keeps hiding at Undo a thread whose Trash the cache queued', async () => {
    mocks.answers.true = 'queued';
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['queued'], 'TRASHED', true, {
      restorePoint,
    });
    const stopShowing = showEmailUndo(restorePoint, ['queued']);
    // Its Trash's prediction is in the cache: the restore's shows it.
    expect(held('queued')).toBe(true);
    stopShowing();
    emailTrashHoldsOf(['queued'])(['queued']);
  });

  it('shows the threads of a large Undo it predicts once its last batch is in the queue', async () => {
    const ids = Array.from({ length: 33 }, (_, i) => `thread-${i}`);
    onTestFinished(() => emailTrashHoldsOf(ids)(ids));
    mocks.readRecordsByKeys.mockImplementation(
      async (_host, _selection, keys: string[]) => ({
        records: keys.map((recordKey) => ({
          recordKey,
          record: { ...BEFORE_TRASH, id: recordKey.split(':')[1] },
        })),
      })
    );
    mocks.answers.false = 'queued-later';
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(ids, 'TRASHED', true, { restorePoint });
    const undone = setEmailMailboxFolderStates(ids, 'TRASHED', false, {
      restorePoint,
    });
    await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(1));
    mocks.enqueues[0]();
    await vi.waitFor(() => expect(mocks.enqueues).toHaveLength(2));
    expect(held('thread-0')).toBe(true);
    mocks.enqueues[1]();
    expect(held('thread-0') || held('thread-32')).toBe(false);
    await undone;
  });

  // The operation the cache names when the Trash, its first write, commits.
  const trashOperation = () =>
    makeOperation(
      'mutation',
      createRequest(SetEmailThreadFolderStatesDocument, {
        input: { threadIds: ['one', 'two'], field: 'TRASHED', value: true },
      }),
      {
        url: '',
        requestPolicy: 'network-only',
        ...optimisticMutationContext({}, { uuid: uuid(0) }),
      }
    );

  it("leaves the Trash's re-read of Mail lists to its queued Undo until the restore is answered", async () => {
    mocks.answers.true = 'queued';
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint,
    });
    const trash = trashOperation();
    expect(emailTrashRereadLeftToRestore(trash)).toBe(false);

    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
      restorePoint,
    });
    expect(emailTrashRereadLeftToRestore(trash)).toBe(true);
    settle({
      mutationUuid: uuid(1),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(emailTrashRereadLeftToRestore(trash)).toBe(false);
    expect(mocks.refresh).not.toHaveBeenCalled();
  });

  it('reads the Mail lists again when the Trash left its re-read to a restore the cache never queued', async () => {
    mocks.answers.true = 'queued';
    mocks.answers.false = 'answer';
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint,
    });
    const trash = trashOperation();
    // The Trash commits while the restore is being sent.
    const skipped: boolean[] = [];
    mocks.onSend = (value) => {
      if (!value) skipped.push(emailTrashRereadLeftToRestore(trash));
    };
    onTestFinished(() => {
      mocks.onSend = undefined;
    });
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
      restorePoint,
    });
    expect(skipped).toEqual([true]);
    expect(mocks.refresh).toHaveBeenCalledOnce();
    expect(emailTrashRereadLeftToRestore(trash)).toBe(false);
  });

  it('leaves no re-read to a restore sent without the queue when the Trash did not commit meanwhile', async () => {
    mocks.answers.true = 'queued';
    mocks.answers.false = 'answer';
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint,
    });
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false, {
      restorePoint,
    });
    expect(emailTrashRereadLeftToRestore(trashOperation())).toBe(false);
    expect(mocks.refresh).not.toHaveBeenCalled();
  });

  it('stops hiding it when the restore is refused, leaving it to the Trash', async () => {
    await trashThenUndo();
    settle({
      mutationUuid: uuid(1),
      transactionId: 'queued',
      status: 'permanently-failed',
      error: 'refused',
    });
    expect(held('two')).toBe(false);
  });

  it('stops hiding it when the queue is reset', async () => {
    await trashThenUndo();
    for (const listener of [...mocks.generations]) listener({ queue: 'reset' });
    expect(held('two')).toBe(false);
  });

  it("stops hiding it after a Trash hold's time while the restore waits offline", async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    // Queued too, the Trash's own hold has no time limit to end it first.
    mocks.answers.true = 'queued';
    await trashThenUndo();
    await vi.advanceTimersByTimeAsync(EMAIL_TRASH_HOLD_MS - 1);
    expect(held('two')).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(held('two')).toBe(false);
  });

  it('stops hiding it once a restore sent without the queue is answered', async () => {
    mocks.answers.false = 'answer';
    await trashThenUndo();
    expect(held('two')).toBe(false);
  });

  it('leaves a newer Trash of the thread hiding it when the restore is answered', async () => {
    await trashThenUndo();
    await setEmailMailboxFolderStates(['two'], 'TRASHED', true, {
      restorePoint: emailTrashRestorePoint(),
    });
    settle({
      mutationUuid: uuid(1),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(held('two')).toBe(true);
  });

  it('shows each batch of a large Undo as its own restore is answered', async () => {
    const ids = Array.from({ length: 33 }, (_, i) => `thread-${i}`);
    onTestFinished(() => emailTrashHoldsOf(ids)(ids));
    mocks.readRecordsByKeys.mockResolvedValue({ records: [] });
    const restorePoint = emailTrashRestorePoint();
    await setEmailMailboxFolderStates(ids, 'TRASHED', true, { restorePoint });
    await setEmailMailboxFolderStates(ids, 'TRASHED', false, { restorePoint });
    expect(mocks.contexts).toHaveLength(4);

    settle({
      mutationUuid: uuid(3),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(held('thread-32')).toBe(false);
    expect(held('thread-0')).toBe(true);
    settle({
      mutationUuid: uuid(2),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(held('thread-0')).toBe(false);
  });

  it('shows a thread a Restore names at once, without a restore point', async () => {
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', true, {
      restorePoint: emailTrashRestorePoint(),
    });
    await setEmailMailboxFolderStates(['two'], 'TRASHED', false);
    expect(held('two')).toBe(false);
  });
});

describe('a restore keeps its threads in Mail lists', () => {
  const restored = (id: string) =>
    restoredEmailKeys().has(`GraphqlSoupEmailThread:${id}`);
  const uuid = (call: number) =>
    (mocks.contexts[call].optimisticMutation as { uuid: string }).uuid;
  const deletion = (id: string) => ({
    __typename: 'GraphqlCacheDeletion',
    graphqlTypeName: 'GraphqlSoupEmailThread',
    entityId: id,
  });
  const update = (id: string) => ({
    __typename: 'SoupUpdated',
    item: { __typename: 'GraphqlSoupEmailThread', id },
  });
  const frame = (...patches: unknown[]) =>
    makeResult(
      makeOperation('subscription', createRequest(SoupUpdatesDocument, {}), {
        url: '',
        requestPolicy: 'network-only',
      }),
      { data: { soupUpdates: patches } }
    );
  const acknowledge = (answer: EmailTrashAcknowledgement) => {
    for (const listener of [...mocks.acknowledged]) listener(answer);
  };

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.contexts.length = 0;
    mocks.answers.true = 'answer';
    mocks.answers.false = 'queued';
    mocks.host = { disabled: false };
    // A Trash of the threads ends restore holds an earlier test left.
    holdEmailTrash(emailFolderWrite('reset'), ['one', 'two']).release();
    mocks.settled.clear();
    mocks.generations.clear();
    mocks.acknowledged.clear();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("holds the threads it restores until it is answered, then for a Trash hold's time", async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false);
    expect(restored('one') && restored('two')).toBe(true);
    // The answer refuses one thread; the settlement only says it committed.
    acknowledge({ mutationUuid: uuid(0), threadIds: ['one'] });
    settle({
      mutationUuid: uuid(0),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(restored('one')).toBe(true);
    expect(restored('two')).toBe(false);
    vi.advanceTimersByTime(EMAIL_TRASH_HOLD_MS - 1);
    expect(restored('one')).toBe(true);
    vi.advanceTimersByTime(1);
    expect(restored('one')).toBe(false);
    expect(mocks.settled.size).toBe(0);
  });

  it("holds for a Trash hold's time from an answer that comes late", async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    await setEmailMailboxFolderStates(['one'], 'TRASHED', false);
    vi.advanceTimersByTime(EMAIL_TRASH_HOLD_MS - 1);
    settle({
      mutationUuid: uuid(0),
      transactionId: 'queued',
      status: 'committed',
    });
    vi.advanceTimersByTime(EMAIL_TRASH_HOLD_MS - 1);
    expect(restored('one')).toBe(true);
    vi.advanceTimersByTime(1);
    expect(restored('one')).toBe(false);
  });

  it("lets its threads go and reads a kept deletion again when no answer comes within a Trash hold's time", async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    await setEmailMailboxFolderStates(['one', 'two'], 'TRASHED', false);
    const recheck = vi.fn();
    withoutDeferredEmailDeletions(frame(deletion('one')), recheck);
    vi.advanceTimersByTime(EMAIL_TRASH_HOLD_MS - 1);
    expect(restored('one')).toBe(true);
    expect(recheck).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(restored('one') || restored('two')).toBe(false);
    expect(recheck.mock.calls).toEqual([
      ['one', deletion('one'), expect.any(Number), 'deletion'],
    ]);
  });

  it("holds a restore answered without the queue for a Trash hold's time", async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    mocks.answers.false = 'answer';
    await setEmailMailboxFolderStates(['one'], 'TRASHED', false);
    expect(restored('one')).toBe(true);
    vi.advanceTimersByTime(EMAIL_TRASH_HOLD_MS);
    expect(restored('one')).toBe(false);
  });

  it.each([
    [
      'the restore is refused',
      () =>
        settle({
          mutationUuid: uuid(0),
          transactionId: 'queued',
          status: 'permanently-failed',
          error: 'refused',
        }),
    ],
    [
      'the queue is reset',
      () => {
        for (const listener of [...mocks.generations])
          listener({ queue: 'reset' });
      },
    ],
    [
      'a newer Trash takes the thread',
      () => holdEmailTrash(emailFolderWrite('newer'), ['one']).release(),
    ],
  ])('ends at once when %s', async (_case, end) => {
    await setEmailMailboxFolderStates(['one'], 'TRASHED', false);
    expect(restored('one')).toBe(true);
    end();
    expect(restored('one')).toBe(false);
  });

  it("keeps the Trash's realtime deletion of a restored thread from the cache and reads it again once the restore is answered", async () => {
    await setEmailMailboxFolderStates(['one'], 'TRASHED', false);
    const recheck = vi.fn();
    const kept = withoutDeferredEmailDeletions(
      frame(deletion('one'), deletion('two'), update('three')),
      recheck
    );
    expect(kept.data.soupUpdates).toEqual([deletion('two'), update('three')]);
    expect(recheck).not.toHaveBeenCalled();

    settle({
      mutationUuid: uuid(0),
      transactionId: 'queued',
      status: 'committed',
    });
    expect(recheck.mock.calls).toEqual([
      ['one', deletion('one'), expect.any(Number), 'deletion'],
    ]);
    // One that lands after the answer is read again at once.
    expect(
      withoutDeferredEmailDeletions(frame(deletion('one')), recheck).data
        .soupUpdates
    ).toEqual([]);
    expect(recheck.mock.calls).toEqual([
      ['one', deletion('one'), expect.any(Number), 'deletion'],
      ['one', deletion('one'), expect.any(Number), 'deletion'],
    ]);
  });

  it('reads a thread whose deletion it kept again when the restore is refused', async () => {
    await setEmailMailboxFolderStates(['one'], 'TRASHED', false);
    const recheck = vi.fn();
    withoutDeferredEmailDeletions(frame(deletion('one')), recheck);
    settle({
      mutationUuid: uuid(0),
      transactionId: 'queued',
      status: 'permanently-failed',
      error: 'refused',
    });
    expect(recheck.mock.calls).toEqual([
      ['one', deletion('one'), expect.any(Number), 'deletion'],
    ]);
    // The hold is over: a later deletion goes to the cache.
    const later = frame(deletion('one'));
    expect(withoutDeferredEmailDeletions(later, recheck)).toBe(later);
  });

  it('leaves every frame alone when no restore holds its threads', () => {
    const result = frame(deletion('one'), update('two'));
    const recheck = vi.fn();
    expect(withoutDeferredEmailDeletions(result, recheck)).toBe(result);
    expect(recheck).not.toHaveBeenCalled();
  });
});

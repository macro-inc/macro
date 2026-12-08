import type { TraceContext } from '@macro-inc/observability';
import {
  MoveEntitiesDocument,
  SaveEmailDraftDocument,
  SetEmailThreadFolderStatesDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  CombinedError,
  createClient,
  createRequest,
  makeOperation,
  type Operation,
  stringifyDocument,
} from '@urql/core';
import { type DocumentNode, getOperationAST, parse } from 'graphql';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { filter, makeSubject, mergeMap, pipe } from 'wonka';
import {
  mutationTraceParentOf,
  TRACE_PARENT_CONTEXT_KEY,
} from '../../urql-solid/trace-parent-exchange';
import { CacheSettlementUnwrittenError } from '../host/errors';
import type { CacheHost } from '../host/types';
import {
  type ClaimedMutation,
  type CommitOptimisticWriteResult,
  type EnqueueOptimisticMutationResult,
  INITIAL_CACHE_REVISION,
  type MutationInspection,
  parseCacheRevision,
} from '../protocol';
import { cacheSessionGeneration } from '../session-generation';
import type { MutationQueueOwner } from './mutation-queue-owner';
import {
  createMutationQueueRunner,
  type MutationQueueRunner,
  type MutationQueueRunnerDeps,
  queueAttemptOf,
  withQueueRequestTimeout,
} from './mutation-queue-runner';
import {
  type MutationAttemptTelemetry,
  type MutationQueueTelemetry,
  NOOP_MUTATION_ATTEMPT_TELEMETRY,
  NOOP_MUTATION_QUEUE_TELEMETRY,
} from './mutation-queue-telemetry';
import {
  optimisticMutationContext,
  optimisticMutationDispositionOf,
} from './optimistic';

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
function operation(
  document: DocumentNode = SaveEmailDraftDocument,
  variables: object = { input: { draftId: 'draft', subject: 'Draft' } }
): Operation {
  return makeOperation(
    'mutation',
    createRequest(parse(stringifyDocument(document)), variables),
    { url: 'http://test', requestPolicy: 'cache-first' }
  );
}
function foregroundSave(): Operation {
  const source = operation();
  return makeOperation('mutation', source, {
    ...source.context,
    normalizedCacheOptimistic: {
      uuid: crypto.randomUUID(),
      optimisticResponse: {},
      waitForQueue: true,
    },
  });
}
const moveOperation = () =>
  operation(MoveEntitiesDocument, {
    inputs: [{ entity: { id: 'doc-1', type: 'DOCUMENT' } }],
  });
function enqueue(
  op: Operation,
  generation: string,
  claim = true
): EnqueueOptimisticMutationResult {
  const mutation: ClaimedMutation = {
    transactionId: '1',
    uuid: 'same-attempt',
    query: stringifyDocument(op.query),
    operationName: getOperationAST(op.query)?.name?.value,
    variables: op.variables ?? {},
    leaseGeneration: generation,
    attemptCount: Number(generation),
    serverFailureCount: 0,
    superseded: false,
    requiresConfirmation: false,
  };
  return {
    transactionId: mutation.transactionId,
    revision: parseCacheRevision(generation),
    revisionAdvanced: true,
    changed: [],
    affectedOps: [],
    reset: false,
    upsertKind: { kind: 'inserted' },
    initialClaim: claim
      ? { kind: 'claimed', mutation }
      : { kind: 'not-runnable' },
  };
}
/** An owner that cannot judge whether another page has gone. */
const PLAIN_OWNER: MutationQueueOwner = {
  claimOwner: () => 'owner',
  holds: () => true,
  departed: () => undefined,
  hasDeparted: async () => false,
  dispose: () => {},
};
function fixture(
  options: MutationQueueRunnerDeps['options'] = {},
  owner: MutationQueueOwner = PLAIN_OWNER
) {
  const forwarded: Operation[] = [];
  const commit = vi.fn<CacheHost['commitOptimisticWrite']>(
    async () =>
      ({
        kind: 'committed',
        revision: INITIAL_CACHE_REVISION,
        revisionAdvanced: true,
        changed: [],
        affectedOps: [],
        reset: false,
      }) satisfies CommitOptimisticWriteResult
  );
  const host = {
    commitOptimisticWrite: commit,
    deferOptimisticWrite: vi.fn(async () => ({ kind: 'deferred' })),
    rollbackOptimisticWrite: vi.fn(async () => ({
      kind: 'rolled-back',
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: [],
      affectedOps: [],
      reset: false,
    })),
    currentRevision: async () => INITIAL_CACHE_REVISION,
    claimNextMutation: async () => undefined,
  } as unknown as CacheHost;
  const revalidate = vi.fn<MutationQueueRunnerDeps['revalidate']>(
    async () => {}
  );
  const replayExplicitEffects = vi.fn(() => undefined);
  const deleteReportedRecords = vi.fn(async () => ({ attempted: false }));
  let runner!: MutationQueueRunner;
  runner = createMutationQueueRunner({
    host,
    client: createClient({
      url: 'http://test',
      exchanges: [
        () => (source) =>
          pipe(
            source,
            filter((op) => op.kind === 'mutation'),
            mergeMap((op) => {
              forwarded.push(op);
              return makeSubject<import('@urql/core').OperationResult>().source;
            })
          ),
      ],
    }),
    options,
    owner,
    forward: (op) => forwarded.push(op),
    writeThrough: (result) =>
      runner.settle(result, queueAttemptOf(result.operation)!),
    cacheDocument: (op) => ({
      query: stringifyDocument(op.query),
      operationName: getOperationAST(op.query)?.name?.value,
      variables: op.variables ?? {},
    }),
    deleteReportedRecords,
    replayExplicitEffects,
    revalidate,
  });
  return {
    runner,
    forwarded,
    commit,
    host,
    revalidate,
    replayExplicitEffects,
    deleteReportedRecords,
  };
}

it.each([
  {
    saveEmailDraft: {
      draftId: 'canonical-draft',
      thread: { id: 'canonical-thread' },
    },
  },
  {
    moveEntities: {
      results: [{ __typename: 'GraphqlMutationError', message: 'No access' }],
    },
  },
])(
  'keeps a stale server outcome and journal data while suppressing cache publication: %j',
  async (data) => {
    const journal = vi.fn(async () => {});
    const { runner, forwarded, commit, revalidate, replayExplicitEffects } =
      fixture({
        onMutationAttemptResult: journal,
      });
    const op = operation();
    const revalidations = [
      {
        query: 'query PropertyParent { user { id } }',
        operationName: 'PropertyParent',
        variablesJson: '{}',
        onlyOnLinkFailure: true,
      },
    ];
    commit.mockResolvedValue({
      kind: 'committed',
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: [],
      affectedOps: [],
      reset: false,
      revalidations,
    });
    await runner.admit(op, enqueue(op, '1'), runner.epoch());
    await cacheSessionGeneration.transition(async () => {});
    const result = {
      operation: forwarded[0],
      data,
      stale: false,
      hasNext: false,
    };
    const settled = await runner.settle(result, queueAttemptOf(forwarded[0])!);
    expect(journal).toHaveBeenCalledWith(expect.anything(), result, false);
    expect(commit).toHaveBeenCalledWith(
      '1',
      { owner: 'owner', generation: '1' },
      expect.objectContaining({
        data,
        generation: forwarded[0].context.cacheSessionGeneration,
      })
    );
    expect(journal.mock.invocationCallOrder[0]).toBeLessThan(
      commit.mock.invocationCallOrder[0]
    );
    expect(settled.data).toEqual(data);
    expect(
      settled.extensions?.normalizedCacheMutationDisposition
    ).toMatchObject({ kind: 'committed' });
    expect(replayExplicitEffects).not.toHaveBeenCalled();
    expect(revalidate).toHaveBeenCalledOnce();
    expect(revalidate).toHaveBeenCalledWith(
      revalidations,
      expect.anything(),
      [],
      true
    );
  }
);

it.each([
  { outcome: { kind: 'committed' as const }, disposition: 'committed' },
  {
    outcome: {
      kind: 'committed-superseded' as const,
      replacementTransactionId: '2',
    },
    disposition: 'superseded',
  },
])(
  'applies nothing from a confirmed response the cache could not write: $disposition',
  async ({ outcome, disposition }) => {
    const onCacheError = vi.fn();
    const {
      runner,
      forwarded,
      commit,
      revalidate,
      replayExplicitEffects,
      deleteReportedRecords,
    } = fixture({ onCacheError });
    const op = operation();
    commit.mockResolvedValue({
      ...outcome,
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: [],
      affectedOps: ['draft-query'],
      reset: false,
      unwritableResponse: 'unknown field `subject`',
    });
    await runner.admit(op, enqueue(op, '1'), runner.epoch());
    const data = {
      saveEmailDraft: { draftId: 'canonical-draft', subject: 'Draft' },
    };
    const settled = await runner.settle(
      { operation: forwarded[0], data, stale: false, hasNext: false },
      queueAttemptOf(forwarded[0])!
    );
    // The server applied the write, so it settles as applied, not as failed.
    expect(
      settled.extensions?.normalizedCacheMutationDisposition
    ).toMatchObject({ kind: disposition });
    expect(onCacheError).toHaveBeenCalledWith(
      expect.objectContaining({ message: 'unknown field `subject`' }),
      expect.anything()
    );
    expect(deleteReportedRecords).not.toHaveBeenCalled();
    expect(replayExplicitEffects).not.toHaveBeenCalled();
    expect(revalidate).toHaveBeenCalledOnce();
    expect(revalidate).toHaveBeenCalledWith(
      [],
      expect.anything(),
      ['draft-query'],
      true
    );
  }
);

it.each([false, true])(
  'ignores an older lease arriving after a newer draft claim, already settled: %s',
  async (settled) => {
    const { runner, forwarded, commit } = fixture();
    await runner.admit(operation(), enqueue(operation(), '3'), runner.epoch());
    const result = {
      operation: forwarded[0],
      data: { saveEmailDraft: { draftId: 'draft', subject: 'Draft' } },
      stale: false,
      hasNext: false,
    };
    if (settled) await runner.settle(result, queueAttemptOf(forwarded[0])!);
    await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
    expect(forwarded).toHaveLength(1);
    if (!settled) await runner.settle(result, queueAttemptOf(forwarded[0])!);
    expect(commit).toHaveBeenCalledOnce();
    expect(commit).toHaveBeenCalledWith(
      '1',
      { owner: 'owner', generation: '3' },
      expect.anything()
    );
  }
);

it('ignores a late unclaimed enqueue acknowledgement without releasing a newer claim', async () => {
  const { runner, forwarded, commit } = fixture();
  await runner.admit(operation(), enqueue(operation(), '4'), runner.epoch());
  await runner.admit(
    operation(),
    enqueue(operation(), '2', false),
    runner.epoch()
  );
  await runner.settle(
    {
      operation: forwarded[0],
      data: { saveEmailDraft: { draftId: 'draft', subject: 'Draft' } },
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(forwarded).toHaveLength(1);
  expect(commit).toHaveBeenCalledOnce();
});

it('ignores a late claim from an earlier transaction after advancing the head', async () => {
  const { runner, forwarded, commit } = fixture();
  await runner.admit(operation(), enqueue(operation(), '3'), runner.epoch());
  const old = enqueue(operation(), '9');
  old.transactionId = '0';
  if (old.initialClaim.kind === 'claimed')
    old.initialClaim.mutation.transactionId = '0';
  await runner.admit(operation(), old, runner.epoch());
  await runner.settle(
    {
      operation: forwarded[0],
      data: { saveEmailDraft: { draftId: 'draft', subject: 'Draft' } },
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(forwarded).toHaveLength(1);
  expect(commit).toHaveBeenCalledOnce();
});

it('still routes an older head enqueue after a newer tail acknowledgement', async () => {
  const { runner, forwarded } = fixture();
  const tail = enqueue(operation(), '3', false);
  tail.transactionId = '2';
  await runner.admit(operation(), tail, runner.epoch());
  await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
  expect(forwarded).toHaveLength(1);
  expect(getOperationAST(forwarded[0].query)?.name?.value).toBe(
    'SaveEmailDraft'
  );
});

it('clears claim watermarks when storage resets and reuses queue identities', async () => {
  const { runner, forwarded } = fixture();
  await runner.admit(operation(), enqueue(operation(), '3'), runner.epoch());
  runner.resetStorage();
  await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
  expect(forwarded).toHaveLength(2);
});

it('preserves a pump claim when its unclaimed enqueue acknowledgement arrives afterward', async () => {
  const { runner, forwarded, commit, host } = fixture();
  const current = enqueue(operation(), '5');
  if (current.initialClaim.kind !== 'claimed') throw new Error('Missing claim');
  const claim = current.initialClaim.mutation;
  vi.spyOn(host, 'claimNextMutation').mockResolvedValueOnce(claim);
  runner.start();
  await vi.advanceTimersByTimeAsync(0);
  expect(forwarded).toHaveLength(1);
  await runner.admit(
    operation(),
    enqueue(operation(), '3', false),
    runner.epoch()
  );
  await runner.settle(
    {
      operation: forwarded[0],
      data: { saveEmailDraft: { draftId: 'draft', subject: 'Draft' } },
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(commit).toHaveBeenCalledOnce();
  expect(commit).toHaveBeenCalledWith(
    '1',
    { owner: 'owner', generation: '5' },
    expect.anything()
  );
});

function recordingTelemetry() {
  const attempts: Array<{ sent: string[]; finished: unknown[][] }> = [];
  const attemptTrace = { run: <T>(work: () => T) => work() };
  const run = vi.fn((work: () => unknown, _parent?: TraceContext) => work());
  const telemetry = {
    ...NOOP_MUTATION_QUEUE_TELEMETRY,
    attempt: () => {
      const record = { sent: [] as string[], finished: [] as unknown[][] };
      attempts.push(record);
      return {
        run: <T>(work: () => T, parent?: TraceContext) =>
          run(work, parent) as T,
        sent: (mode) => {
          record.sent.push(mode);
        },
        traceContext: () => attemptTrace,
        finish: (...args) => {
          record.finished.push(args);
        },
      } satisfies MutationAttemptTelemetry;
    },
  };
  return { telemetry, attempts, run, attemptTrace };
}

const savedDraft = { saveEmailDraft: { draftId: 'draft', subject: 'Draft' } };

it("ends a live attempt once, as committed, with the commit's engine timing", async () => {
  const { telemetry, attempts } = recordingTelemetry();
  const { runner, forwarded, commit } = fixture({
    mutationQueueTelemetry: telemetry,
  });
  const engine = { lockWaitMs: 2_250, lockHoldMs: 9 };
  commit.mockResolvedValueOnce({
    kind: 'committed',
    revision: INITIAL_CACHE_REVISION,
    revisionAdvanced: true,
    changed: [],
    affectedOps: [],
    reset: false,
    engine,
  });
  await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
  await runner.settle(
    { operation: forwarded[0], data: savedDraft, stale: false, hasNext: false },
    queueAttemptOf(forwarded[0])!
  );
  expect(attempts).toEqual([
    {
      sent: ['live'],
      finished: [
        ['committed', { commitMs: expect.any(Number), commitEngine: engine }],
      ],
    },
  ]);
});

it('records how long a commit that failed took', async () => {
  const { telemetry, attempts } = recordingTelemetry();
  const onCacheError = vi.fn();
  const { runner, forwarded, commit } = fixture({
    mutationQueueTelemetry: telemetry,
    onCacheError,
  });
  commit.mockRejectedValueOnce(new Error('native commit lost'));
  await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
  await runner.settle(
    { operation: forwarded[0], data: savedDraft, stale: false, hasNext: false },
    queueAttemptOf(forwarded[0])!
  );
  expect(attempts[0]?.finished).toEqual([
    [
      'ack-lost',
      { commitMs: expect.any(Number), retryDelayMs: expect.any(Number) },
    ],
  ]);
});

it('tells a settlement a retired host refused from other lost answers', async () => {
  const { telemetry, attempts } = recordingTelemetry();
  const { runner, forwarded, commit } = fixture({
    mutationQueueTelemetry: telemetry,
  });
  commit.mockRejectedValueOnce(new CacheSettlementUnwrittenError());
  await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
  await runner.settle(
    { operation: forwarded[0], data: savedDraft, stale: false, hasNext: false },
    queueAttemptOf(forwarded[0])!
  );
  expect(attempts[0]?.finished).toEqual([
    [
      'ack-lost',
      expect.objectContaining({ errorCode: 'LOCAL_SETTLEMENT_UNWRITTEN' }),
    ],
  ]);
});

it('sends a queued request inside its attempt span', async () => {
  const { telemetry, run } = recordingTelemetry();
  const { runner, forwarded } = fixture({ mutationQueueTelemetry: telemetry });
  await runner.admit(operation(), enqueue(operation(), '1'), runner.epoch());
  const transport = vi.fn(async () => new Response('{}', { status: 200 }));
  const op = makeOperation(forwarded[0].kind, forwarded[0], {
    ...forwarded[0].context,
    fetch: transport,
  });
  await withQueueRequestTimeout(op).context.fetch!('http://test', {});
  expect(run).toHaveBeenCalledOnce();
  expect(transport).toHaveBeenCalledOnce();
});

it('reports a retried server failure with its backoff', async () => {
  const { telemetry, attempts } = recordingTelemetry();
  const { runner, forwarded } = fixture({
    mutationQueueTelemetry: telemetry,
    shouldRetryMutation: () => true,
  });
  await runner.admit(operation(), enqueue(operation(), '2'), runner.epoch());
  const attempt = queueAttemptOf(forwarded[0])!;
  attempt.response = new Response(null, { status: 503 });
  await runner.settle(
    { operation: forwarded[0], data: savedDraft, stale: false, hasNext: false },
    attempt
  );
  expect(attempts[0]?.finished).toEqual([
    [
      'retry-scheduled',
      {
        failure: 'server',
        errorCode: undefined,
        httpStatus: 503,
        retryDelayMs: 2_000,
      },
    ],
  ]);
});

it('reports retry exhaustion apart from a permanent rollback', async () => {
  const { telemetry, attempts } = recordingTelemetry();
  const { runner, forwarded } = fixture({
    mutationQueueTelemetry: telemetry,
    shouldRetryMutation: () => true,
  });
  const exhausted = enqueue(operation(), '10');
  if (exhausted.initialClaim.kind !== 'claimed')
    throw new Error('Missing claim');
  exhausted.initialClaim.mutation.serverFailureCount = 9;
  await runner.admit(operation(), exhausted, runner.epoch());
  await runner.settle(
    {
      operation: forwarded[0],
      data: undefined,
      error: new CombinedError({
        graphQLErrors: [
          { message: 'boom', extensions: { code: 'INTERNAL' }, path: ['x'] },
        ],
      }),
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(attempts[0]?.finished).toEqual([
    [
      'retry-exhausted',
      { failure: 'server', errorCode: 'INTERNAL', httpStatus: undefined },
    ],
  ]);
});

const GONE = 'exchange-live:gone';

/** The queue head as an inspection reports it, claimed by `leaseOwner`. */
function headLeasedBy(
  leaseOwner: string,
  expiresAtMs = Date.now() + 300_000,
  generation = '4',
  transactionId = '1'
): MutationInspection {
  return {
    transactionId,
    uuid: 'same-attempt',
    superseded: false,
    query: stringifyDocument(operation().query),
    operationName: 'SaveEmailDraft',
    variables: {},
    clientMetadata: null,
    optimisticData: savedDraft,
    lease: { owner: leaseOwner, generation, expiresAtMs },
  };
}

/** A live owner; `departure` says when another live owner's page goes. */
function liveOwner(departure: () => Promise<void>) {
  return {
    claimOwner: () => 'exchange-live:here',
    holds: () => true,
    dispose: () => {},
    hasDeparted: async () => false,
    departed: vi.fn((leaseOwner: string) =>
      leaseOwner.startsWith('exchange-live:') ? departure() : undefined
    ),
  } satisfies MutationQueueOwner;
}

function claimOf(result: EnqueueOptimisticMutationResult): ClaimedMutation {
  if (result.initialClaim.kind !== 'claimed') throw new Error('Missing claim');
  return result.initialClaim.mutation;
}

it('releases the claim a departed page left on the head, then sends the head', async () => {
  const { runner, forwarded, host } = fixture(
    {},
    liveOwner(async () => {})
  );
  host.inspectMutations = vi.fn(async () => [headLeasedBy(GONE)]);
  const claim = vi
    .spyOn(host, 'claimNextMutation')
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce(claimOf(enqueue(operation(), '5')));
  const startedAt = Date.now();
  runner.start();
  // A request the page left in flight gets a second to land.
  await vi.advanceTimersByTimeAsync(999);
  expect(host.deferOptimisticWrite).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(2);
  expect(host.deferOptimisticWrite).toHaveBeenCalledWith(
    '1',
    { owner: GONE, generation: '4' },
    startedAt + 1_000,
    'Lease owner left'
  );
  expect(claim).toHaveBeenCalledTimes(2);
  const [leaseOwner, nowMs, leaseExpiresAtMs] = claim.mock.lastCall!;
  expect(leaseOwner).toBe('exchange-live:here');
  expect(leaseExpiresAtMs).toBe(nowMs + 300_000);
  expect(forwarded).toHaveLength(1);
  expect(queueAttemptOf(forwarded[0])?.leaseOwner).toBe('exchange-live:here');
});

it('keeps a claim while the page that holds it is open, watching it once', async () => {
  const owner = liveOwner(() => new Promise<void>(() => {}));
  const { runner, forwarded, host } = fixture({}, owner);
  host.inspectMutations = vi.fn(async () => [headLeasedBy(GONE)]);
  runner.start();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(host.inspectMutations).toHaveBeenCalledTimes(3);
  expect(owner.departed).toHaveBeenCalledOnce();
  expect(host.deferOptimisticWrite).not.toHaveBeenCalled();
  expect(forwarded).toEqual([]);
});

it.each(['departed', 'open'] as const)(
  'handles a foreground save blocked by a lease whose page is %s',
  async (page) => {
    const departure = Promise.withResolvers<void>();
    const { runner, forwarded, host } = fixture(
      {},
      {
        ...liveOwner(() => departure.promise),
        hasDeparted: async () => page === 'departed',
      }
    );
    const save = foregroundSave();
    const queued = { ...enqueue(save, '1', false), transactionId: '2' };
    const savedClaim = {
      ...claimOf(enqueue(save, '1')),
      transactionId: '2',
    };
    host.inspectMutations = vi.fn(async () => [headLeasedBy(GONE)]);
    const claim = vi.spyOn(host, 'claimNextMutation');
    if (page === 'departed') departure.resolve();
    const completed = vi.fn();
    const admitted = runner.admit(save, queued, runner.epoch()).then(completed);
    await vi.advanceTimersByTimeAsync(1);
    expect(forwarded).toEqual([]);

    if (page === 'departed') {
      expect(completed).not.toHaveBeenCalled();
      claim.mockResolvedValueOnce(savedClaim);
      await vi.advanceTimersByTimeAsync(1_000);
      expect(forwarded.map((op) => op.key)).toEqual([save.key]);
      expect(completed).toHaveBeenCalledWith(undefined);
    } else {
      expect(completed).toHaveBeenCalledWith(
        expect.objectContaining({ operation: save })
      );
      expect(host.deferOptimisticWrite).not.toHaveBeenCalled();
    }
    await admitted;
  }
);

it.each(['empty', 'rejected'] as const)(
  'probes again when the %s claim probe predates a foreground admission',
  async (outcome) => {
    const { runner, forwarded, host } = fixture();
    const probe = Promise.withResolvers<ClaimedMutation | undefined>();
    const save = foregroundSave();
    const queued = enqueue(save, '1', false);
    vi.spyOn(host, 'claimNextMutation')
      .mockReturnValueOnce(probe.promise)
      .mockResolvedValueOnce(claimOf(enqueue(save, '1')));
    runner.start();
    await vi.advanceTimersByTimeAsync(0);
    const admitted = runner.admit(save, queued, runner.epoch());
    await vi.advanceTimersByTimeAsync(1);
    if (outcome === 'empty') probe.resolve(undefined);
    else probe.reject(new Error('claim failed'));
    await vi.advanceTimersByTimeAsync(1);
    expect(forwarded.map((op) => op.key)).toEqual([save.key]);
    await expect(admitted).resolves.toBeUndefined();
  }
);

it('claims the foreground save when inspection finds the head lease just expired', async () => {
  const { runner, forwarded, host } = fixture();
  const save = foregroundSave();
  const claim = vi
    .spyOn(host, 'claimNextMutation')
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce(claimOf(enqueue(save, '2')));
  host.inspectMutations = vi.fn(async () => [
    headLeasedBy(GONE, Date.now() - 1),
  ]);

  const admitted = runner.admit(
    save,
    enqueue(save, '1', false),
    runner.epoch()
  );
  await vi.advanceTimersByTimeAsync(0);

  expect(claim).toHaveBeenCalledTimes(2);
  expect(forwarded.map((op) => op.key)).toEqual([save.key]);
  await expect(admitted).resolves.toBeUndefined();
});

it.each([
  ['a claim made without a lock', headLeasedBy('exchange:old')],
  ['an expired claim', headLeasedBy(GONE, Date.now() - 1)],
  [
    'a native engine that reports no lease',
    { ...headLeasedBy(GONE), lease: undefined },
  ],
])('leaves %s to its lease', async (_case, head) => {
  const { runner, host } = fixture(
    {},
    liveOwner(async () => {})
  );
  host.inspectMutations = vi.fn(async () => [head]);
  runner.start();
  await vi.advanceTimersByTimeAsync(0);
  expect(host.inspectMutations).toHaveBeenCalledOnce();
  expect(host.deferOptimisticWrite).not.toHaveBeenCalled();
});

it('looks no more than once per poll, however often the queue wakes', async () => {
  const { runner, host } = fixture(
    {},
    liveOwner(() => new Promise<void>(() => {}))
  );
  host.inspectMutations = vi.fn(async () => [headLeasedBy(GONE)]);
  runner.start();
  await vi.advanceTimersByTimeAsync(0);
  for (let wakeup = 0; wakeup < 5; wakeup += 1) {
    runner.wake();
    await vi.advanceTimersByTimeAsync(1_000);
  }
  expect(host.inspectMutations).toHaveBeenCalledOnce();
});

it('does not look while the head waits out its own backoff', async () => {
  const { runner, forwarded, host } = fixture(
    { shouldRetryMutation: () => true },
    liveOwner(async () => {})
  );
  host.inspectMutations = vi.fn(async () => [headLeasedBy(GONE)]);
  await runner.admit(operation(), enqueue(operation(), '2'), runner.epoch());
  const attempt = queueAttemptOf(forwarded[0])!;
  attempt.response = new Response(null, { status: 503 });
  await runner.settle(
    { operation: forwarded[0], data: savedDraft, stale: false, hasNext: false },
    attempt
  );
  runner.wake();
  await vi.advanceTimersByTimeAsync(0);
  expect(host.inspectMutations).not.toHaveBeenCalled();
});

it('keeps the claim when its page cannot be judged after all', async () => {
  const { runner, host } = fixture(
    {},
    liveOwner(async () => {
      throw new Error('lock request failed');
    })
  );
  host.inspectMutations = vi.fn(async () => [headLeasedBy(GONE)]);
  runner.start();
  await vi.advanceTimersByTimeAsync(2_000);
  expect(host.deferOptimisticWrite).not.toHaveBeenCalled();
});

it('releases the claim the departed page holds once it has gone, not the one first seen', async () => {
  const { runner, host } = fixture(
    {},
    liveOwner(async () => {})
  );
  // The page settled the head it held when it was first seen, and claimed the
  // next mutation (generation 1 again) before it went.
  host.inspectMutations = vi
    .fn<() => Promise<MutationInspection[]>>()
    .mockResolvedValueOnce([headLeasedBy(GONE, Date.now() + 300_000, '1')])
    .mockResolvedValue([headLeasedBy(GONE, Date.now() + 300_000, '1', '5')]);
  runner.start();
  await vi.advanceTimersByTimeAsync(1_001);
  expect(
    vi
      .mocked(host.deferOptimisticWrite)
      .mock.calls.map((call) => call.slice(0, 2))
  ).toEqual([['5', { owner: GONE, generation: '1' }]]);
});

it('watches the claim that took the head from a refused release at once', async () => {
  const OTHER = 'exchange-live:other';
  const { runner, host } = fixture(
    {},
    liveOwner(async () => {})
  );
  host.inspectMutations = vi
    .fn<() => Promise<MutationInspection[]>>()
    .mockResolvedValueOnce([headLeasedBy(GONE)])
    .mockResolvedValueOnce([headLeasedBy(GONE)])
    .mockResolvedValue([headLeasedBy(OTHER, Date.now() + 300_000, '5')]);
  vi.mocked(host.deferOptimisticWrite).mockRejectedValueOnce(
    new Error('stale mutation claim')
  );
  const claim = vi.spyOn(host, 'claimNextMutation');
  runner.start();
  await vi.advanceTimersByTimeAsync(2_001);
  expect(
    vi.mocked(host.deferOptimisticWrite).mock.calls.map((call) => call[1])
  ).toEqual([
    { owner: GONE, generation: '4' },
    { owner: OTHER, generation: '5' },
  ]);
  expect(claim).toHaveBeenCalledTimes(2);
});

it('reports a refused release whose claim has left the head, and drains at once', async () => {
  const releases: unknown[] = [];
  const telemetry: MutationQueueTelemetry = {
    ...NOOP_MUTATION_QUEUE_TELEMETRY,
    releaseLease: async (_lease, release) => {
      const outcome = await release();
      releases.push(outcome);
      return outcome;
    },
  };
  const { runner, host } = fixture(
    { mutationQueueTelemetry: telemetry },
    liveOwner(async () => {})
  );
  // Another page released the claim between this page's look and its release.
  host.inspectMutations = vi
    .fn<() => Promise<MutationInspection[]>>()
    .mockResolvedValueOnce([headLeasedBy(GONE)])
    .mockResolvedValueOnce([headLeasedBy(GONE)])
    .mockResolvedValue([{ ...headLeasedBy(GONE), lease: undefined }]);
  vi.mocked(host.deferOptimisticWrite).mockRejectedValueOnce(
    new Error('stale claim for optimistic transaction 1')
  );
  const claim = vi.spyOn(host, 'claimNextMutation');
  runner.start();
  await vi.advanceTimersByTimeAsync(1_001);
  expect(releases).toEqual(['moved']);
  expect(claim).toHaveBeenCalledTimes(2);
});

it('reports a release that failed while its claim still held the head, and tries again at the next poll', async () => {
  const releases: unknown[] = [];
  const telemetry: MutationQueueTelemetry = {
    ...NOOP_MUTATION_QUEUE_TELEMETRY,
    releaseLease: async (_lease, release) => {
      const released = await release();
      releases.push(released);
      return released;
    },
  };
  const { runner, host } = fixture(
    { mutationQueueTelemetry: telemetry },
    liveOwner(async () => {})
  );
  let leased = true;
  host.inspectMutations = vi.fn(async () => [
    leased ? headLeasedBy(GONE) : { ...headLeasedBy(GONE), lease: undefined },
  ]);
  vi.mocked(host.deferOptimisticWrite)
    .mockRejectedValueOnce(new Error('storage unavailable'))
    .mockImplementationOnce(async () => {
      leased = false;
      return { kind: 'deferred' };
    });
  const claim = vi.spyOn(host, 'claimNextMutation');
  runner.start();
  await vi.advanceTimersByTimeAsync(1_000);
  expect(releases).toEqual(['failed']);
  // It looked after the grace and once more after the release, and the same
  // claim still held the head.
  expect(host.inspectMutations).toHaveBeenCalledTimes(3);
  expect(claim).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(30_001);
  expect(releases).toEqual(['failed', 'released']);
  // The release woke the queue at once.
  expect(claim).toHaveBeenCalledTimes(3);
});

describe('a settlement that is never acknowledged', () => {
  const HERE = 'exchange-live:here';
  const OWN_CLAIM = { owner: HERE, generation: '1' };
  const LOST = new Error('owner epoch 1 departed for navigation');
  const OFFLINE = new CombinedError({ networkError: new Error('offline') });

  /** A durable head this page claimed at generation 1 and sent. */
  async function sent(options: MutationQueueRunnerDeps['options'] = {}) {
    let head: MutationInspection | undefined = headLeasedBy(
      HERE,
      Date.now() + 300_000,
      '1'
    );
    const fixed = fixture(
      options,
      liveOwner(() => new Promise<void>(() => {}))
    );
    const { runner, host, forwarded } = fixed;
    host.inspectMutations = vi.fn(async () => (head ? [head] : []));
    const op = operation();
    await runner.admit(op, enqueue(op, '1'), runner.epoch());
    expect(forwarded).toHaveLength(1);
    const attempt = queueAttemptOf(forwarded[0]!)!;
    return {
      ...fixed,
      answer: (answer: { data?: unknown; error?: CombinedError }) =>
        runner.settle(
          {
            operation: forwarded[0]!,
            data: answer.data,
            error: answer.error,
            stale: false,
            hasNext: false,
          },
          attempt
        ),
      headBecomes: (next: MutationInspection | undefined) => {
        head = next;
      },
    };
  }

  it('settles the same answer again under the same claim, and sends nothing', async () => {
    const { commit, forwarded, host, answer } = await sent();
    const claim = vi.spyOn(host, 'claimNextMutation');
    commit.mockRejectedValueOnce(LOST);
    expect(
      optimisticMutationDispositionOf(await answer({ data: savedDraft }))
    ).toMatchObject({ kind: 'queued', confirmed: savedDraft });
    await vi.advanceTimersByTimeAsync(999);
    expect(commit).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(2);
    expect(
      commit.mock.calls.map(([id, token, args]) => [id, token, args.data])
    ).toEqual([
      ['1', OWN_CLAIM, savedDraft],
      ['1', OWN_CLAIM, savedDraft],
    ]);
    expect(host.deferOptimisticWrite).not.toHaveBeenCalled();
    expect(forwarded).toHaveLength(1);
    // Nothing was claimed before the head was settled, and then at once.
    expect(claim.mock.invocationCallOrder[0]).toBeGreaterThan(
      commit.mock.invocationCallOrder[1]!
    );
  });

  it('defers again what failed, and sends it only once claimed again', async () => {
    const { forwarded, host, answer, headBecomes } = await sent({
      shouldRetryMutation: async () => true,
    });
    const defer = vi.mocked(host.deferOptimisticWrite);
    defer.mockRejectedValueOnce(LOST);
    vi.spyOn(host, 'claimNextMutation').mockImplementation(async () => {
      headBecomes(headLeasedBy(HERE, Date.now() + 300_000, '2'));
      return claimOf(enqueue(operation(), '2'));
    });
    await answer({ error: OFFLINE });
    await vi.advanceTimersByTimeAsync(1_001);
    expect(defer.mock.calls.map(([id, token]) => [id, token])).toEqual([
      ['1', OWN_CLAIM],
      ['1', OWN_CLAIM],
    ]);
    expect(forwarded).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1_001);
    expect(forwarded).toHaveLength(2);
    expect(queueAttemptOf(forwarded[1]!)?.leaseGeneration).toBe('2');
  });

  it('rolls back again what the server refused', async () => {
    const { forwarded, host, answer } = await sent();
    const rollback = vi.mocked(host.rollbackOptimisticWrite);
    rollback.mockRejectedValueOnce(LOST);
    await answer({
      error: new CombinedError({ graphQLErrors: [{ message: 'No access' }] }),
    });
    await vi.advanceTimersByTimeAsync(1_001);
    expect(rollback.mock.calls.map(([id, token]) => [id, token])).toEqual([
      ['1', OWN_CLAIM],
      ['1', OWN_CLAIM],
    ]);
    expect(forwarded).toHaveLength(1);
  });

  it.each([
    { retry: true, settlement: 'deferOptimisticWrite' },
    { retry: false, settlement: 'rollbackOptimisticWrite' },
  ] as const)(
    'decides once whether a failed answer is sent again: $retry',
    async ({ retry, settlement }) => {
      // As a policy that counts the failures it is asked about.
      const shouldRetryMutation = vi
        .fn(async () => !retry)
        .mockResolvedValueOnce(retry);
      const onMutationAttemptResult = vi.fn(async () => {});
      const { host, answer } = await sent({
        shouldRetryMutation,
        onMutationAttemptResult,
      });
      const settle = vi.mocked(host[settlement]);
      settle.mockRejectedValueOnce(LOST).mockRejectedValueOnce(LOST);
      await answer({
        error: new CombinedError({ graphQLErrors: [{ message: 'Busy' }] }),
      });
      await vi.advanceTimersByTimeAsync(3_010);
      expect(settle).toHaveBeenCalledTimes(3);
      expect(shouldRetryMutation).toHaveBeenCalledOnce();
      expect(onMutationAttemptResult).toHaveBeenCalledOnce();
    }
  );

  it('keeps to its backoff however often it is woken', async () => {
    const { runner, commit, answer } = await sent();
    commit.mockRejectedValueOnce(LOST);
    await answer({ data: savedDraft });
    for (let wake = 0; wake < 9; wake += 1) {
      await vi.advanceTimersByTimeAsync(100);
      runner.wake();
    }
    expect(commit).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(101);
    expect(commit).toHaveBeenCalledTimes(2);
  });

  it('waits twice as long each time', async () => {
    const { commit, answer } = await sent();
    commit.mockRejectedValue(LOST);
    await answer({ data: savedDraft });
    for (const [afterMs, commits] of [
      [1_001, 2],
      [1_990, 2],
      [20, 3],
      [3_970, 3],
      [40, 4],
    ] as const) {
      await vi.advanceTimersByTimeAsync(afterMs);
      expect(commit).toHaveBeenCalledTimes(commits);
    }
  });

  it.each([
    ['was settled after all', undefined],
    ['ran out', headLeasedBy(HERE, 0, '1')],
    ['was claimed by another page', headLeasedBy(GONE, Infinity, '2')],
    ['was claimed again by this page', headLeasedBy(HERE, Infinity, '2')],
    [
      'belonged to a queue since rebuilt',
      { ...headLeasedBy(HERE, Infinity, '1'), uuid: 'another-attempt' },
    ],
  ])('settles nothing again when its claim %s', async (_case, head) => {
    const { commit, forwarded, answer, headBecomes } = await sent();
    commit.mockRejectedValueOnce(LOST);
    await answer({ data: savedDraft });
    headBecomes(head);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(commit).toHaveBeenCalledOnce();
    expect(forwarded).toHaveLength(1);
  });

  it('tries again at the next poll when the queue cannot be read', async () => {
    const { commit, host, answer } = await sent();
    commit.mockRejectedValueOnce(LOST);
    await answer({ data: savedDraft });
    vi.mocked(host.inspectMutations!).mockRejectedValueOnce(LOST);
    await vi.advanceTimersByTimeAsync(1_001);
    expect(commit).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(30_000);
    expect(commit).toHaveBeenCalledTimes(2);
  });

  it('forgets the answer when storage is reset', async () => {
    const { runner, commit, answer } = await sent();
    commit.mockRejectedValueOnce(LOST);
    await answer({ data: savedDraft });
    runner.resetStorage();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(commit).toHaveBeenCalledOnce();
  });

  it('repeats the settlement in the attempt it repeats', async () => {
    const attempts: unknown[] = [];
    const telemetry: MutationQueueTelemetry = {
      ...NOOP_MUTATION_QUEUE_TELEMETRY,
      attempt: (_mutation, unacknowledged) => {
        const attempt: MutationAttemptTelemetry = {
          run: (send) => send(),
          sent: (mode) => attempts.push(['sent', mode]),
          traceContext: () => undefined,
          finish: (outcome) =>
            attempts.push([outcome, unacknowledged === first]),
        };
        first ??= attempt;
        return attempt;
      },
    };
    let first: MutationAttemptTelemetry | undefined;
    const { commit, answer } = await sent({
      mutationQueueTelemetry: telemetry,
    });
    commit.mockRejectedValueOnce(LOST);
    await answer({ data: savedDraft });
    await vi.advanceTimersByTimeAsync(1_001);
    expect(attempts).toEqual([
      ['sent', 'live'],
      ['ack-lost', false],
      ['committed', true],
    ]);
  });

  it('reads what the repeated settlement revalidates in the attempt that repeats it', async () => {
    const traces: object[] = [];
    const telemetry: MutationQueueTelemetry = {
      ...NOOP_MUTATION_QUEUE_TELEMETRY,
      attempt: () => {
        const trace = { run: <T>(work: () => T) => work() };
        traces.push(trace);
        return {
          ...NOOP_MUTATION_ATTEMPT_TELEMETRY,
          traceContext: () => trace,
        };
      },
    };
    const { commit, revalidate, answer } = await sent({
      mutationQueueTelemetry: telemetry,
    });
    commit.mockRejectedValueOnce(LOST);
    commit.mockResolvedValueOnce({
      kind: 'committed',
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: [],
      affectedOps: [],
      reset: false,
      revalidations: [
        {
          query: 'query PropertyParent { user { id } }',
          operationName: 'PropertyParent',
          variablesJson: '{}',
          onlyOnLinkFailure: false,
        },
      ],
    });
    await answer({ data: savedDraft });
    await vi.advanceTimersByTimeAsync(1_001);
    expect(traces).toHaveLength(2);
    const [, reread] = revalidate.mock.lastCall ?? [];
    expect(reread && mutationTraceParentOf(reread)).toBe(traces[1]);
  });
});

it('hands back a claim whose owner the page let go while it waited for admission', async () => {
  let shown = true;
  const owner: MutationQueueOwner = {
    claimOwner: () => 'exchange-live:here:0',
    holds: (claimedAs) => shown || !claimedAs.startsWith('exchange-live:'),
    departed: () => undefined,
    hasDeparted: async () => false,
    dispose: () => {},
  };
  const { runner, forwarded, host } = fixture(
    {
      beforeMutationAttempt: async () => {
        shown = false;
        return true;
      },
    },
    owner
  );
  await runner.admit(operation(), enqueue(operation(), '2'), runner.epoch());
  expect(forwarded).toEqual([]);
  expect(host.deferOptimisticWrite).toHaveBeenCalledWith(
    '1',
    { owner: 'exchange-live:here:0', generation: '2' },
    expect.any(Number),
    'Admission deferred'
  );
});

it('keeps its owner while a request it sent is unanswered', async () => {
  const letGo = vi.fn();
  const { runner, forwarded } = fixture({}, { ...PLAIN_OWNER, dispose: letGo });
  const op = operation();
  const admitted = runner.admit(op, enqueue(op, '1'), runner.epoch());
  await vi.waitFor(() => expect(forwarded).toHaveLength(1));
  // Retires the attempt, but not the request already on its way.
  runner.resetStorage();
  runner.dispose();
  await admitted;
  expect(letGo).not.toHaveBeenCalled();

  const sent = forwarded[0]!;
  await runner.settle(
    { operation: sent, data: {}, stale: false, hasNext: false },
    queueAttemptOf(sent)!
  );
  expect(letGo).toHaveBeenCalledOnce();
});

it('leaves no drain behind', async () => {
  const { runner } = fixture();
  runner.start();
  expect(vi.getTimerCount()).toBe(1);
  runner.dispose();
  expect(vi.getTimerCount()).toBe(0);
  runner.wake();
  expect(vi.getTimerCount()).toBe(0);
});

it('lets its owner go at once, and sends nothing more, with no request unanswered', async () => {
  const letGo = vi.fn();
  let admit = (_: true) => {};
  const { runner, forwarded, host } = fixture(
    {
      beforeMutationAttempt: () =>
        new Promise((resolve) => {
          admit = resolve;
        }),
    },
    { ...PLAIN_OWNER, dispose: letGo }
  );
  const op = operation();
  const admitted = runner.admit(op, enqueue(op, '1'), runner.epoch());
  await Promise.resolve();
  runner.dispose();
  expect(letGo).toHaveBeenCalledOnce();

  admit(true);
  await admitted;
  expect(forwarded).toEqual([]);
  expect(host.deferOptimisticWrite).toHaveBeenCalledOnce();
});

it('releases an initial claim acknowledged after disposal', async () => {
  const { runner, forwarded, host } = fixture();
  const op = operation();
  const epoch = runner.epoch();
  runner.dispose();

  const result = await runner.admit(op, enqueue(op, '3'), epoch);

  expect(result?.operation.key).toBe(op.key);
  expect(forwarded).toEqual([]);
  expect(host.deferOptimisticWrite).toHaveBeenCalledWith(
    '1',
    { owner: epoch.leaseOwner, generation: '3' },
    Date.now(),
    'Queue runner disposed'
  );
});

// A moved row the server could not read back is left out of its effects, and
// its error sits under it.
function effectError(path: (string | number)[]) {
  return new CombinedError({
    graphQLErrors: [{ message: 'row unavailable', path }],
  });
}
const MOVED = {
  moveEntities: {
    results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
  },
};
const MOVED_ROW_UNREADABLE = effectError([
  'moveEntities',
  'results',
  0,
  'effects',
  0,
  'item',
]);

it('settles a write whose only errors are in its returned rows, reading every list again', async () => {
  const { runner, forwarded, commit, host, revalidate } = fixture();
  const op = moveOperation();
  await runner.admit(op, enqueue(op, '1'), runner.epoch());
  const settled = await runner.settle(
    {
      operation: forwarded[0],
      data: MOVED,
      error: MOVED_ROW_UNREADABLE,
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(settled.error).toBeUndefined();
  expect(settled.extensions?.normalizedCacheMutationDisposition).toMatchObject({
    kind: 'committed',
  });
  expect(commit).toHaveBeenCalledOnce();
  expect(host.rollbackOptimisticWrite).not.toHaveBeenCalled();
  expect(revalidate).toHaveBeenCalledWith([], expect.anything(), [], true);
});

it('fails a write with an error outside its returned rows', async () => {
  const { runner, forwarded, commit, revalidate } = fixture();
  const op = moveOperation();
  await runner.admit(op, enqueue(op, '1'), runner.epoch());
  const settled = await runner.settle(
    {
      operation: forwarded[0],
      // A failure outside the rows nulls the whole non-null payload.
      data: null,
      error: new CombinedError({
        graphQLErrors: [
          ...MOVED_ROW_UNREADABLE.graphQLErrors,
          { message: 'No access', path: ['moveEntities'] },
        ],
      }),
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(settled.error).toBeDefined();
  expect(commit).not.toHaveBeenCalled();
  expect(revalidate).not.toHaveBeenCalledWith(
    expect.anything(),
    expect.anything(),
    expect.anything(),
    true
  );
});

it('keeps the retry for rows missing from an HTTP 5xx reply', async () => {
  const { runner, forwarded, commit } = fixture({
    shouldRetryMutation: () => true,
  });
  const op = moveOperation();
  await runner.admit(op, enqueue(op, '1'), runner.epoch());
  const attempt = queueAttemptOf(forwarded[0])!;
  attempt.response = new Response(null, { status: 503 });
  const settled = await runner.settle(
    {
      operation: forwarded[0],
      data: MOVED,
      error: MOVED_ROW_UNREADABLE,
      stale: false,
      hasNext: false,
    },
    attempt
  );
  expect(commit).not.toHaveBeenCalled();
  expect(settled.extensions?.normalizedCacheMutationDisposition).toMatchObject({
    kind: 'queued',
  });
});

it.each([
  { error: MOVED_ROW_UNREADABLE, refetchAll: true },
  { error: undefined, refetchAll: false },
])(
  'reads every list again after a replay commits without its rows: $refetchAll',
  async ({ error, refetchAll }) => {
    const { runner, forwarded, host, revalidate } = fixture();
    const queued = enqueue(moveOperation(), '5');
    if (queued.initialClaim.kind !== 'claimed')
      throw new Error('Missing claim');
    vi.spyOn(host, 'claimNextMutation').mockResolvedValueOnce(
      queued.initialClaim.mutation
    );
    runner.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(forwarded).toHaveLength(1);
    await runner.settle(
      {
        // The page's exchange sends a replay under the current cache session.
        operation: withQueueRequestTimeout(forwarded[0]),
        data: MOVED,
        error,
        stale: false,
        hasNext: false,
      },
      queueAttemptOf(forwarded[0])!
    );
    expect(revalidate).toHaveBeenCalledOnce();
    expect(revalidate.mock.lastCall?.[3]).toBe(refetchAll);
  }
);

it("reads every list again in a replayed attempt's trace", async () => {
  const { telemetry, attemptTrace } = recordingTelemetry();
  const { runner, forwarded, host, revalidate } = fixture({
    mutationQueueTelemetry: telemetry,
  });
  const queued = enqueue(moveOperation(), '5');
  if (queued.initialClaim.kind !== 'claimed') throw new Error('Missing claim');
  vi.spyOn(host, 'claimNextMutation').mockResolvedValueOnce(
    queued.initialClaim.mutation
  );
  runner.start();
  await vi.advanceTimersByTimeAsync(0);
  expect(forwarded).toHaveLength(1);
  // After a reload no caller is left to name a trace.
  expect(forwarded[0].context[TRACE_PARENT_CONTEXT_KEY]).toBe(attemptTrace);
  await runner.settle(
    {
      operation: withQueueRequestTimeout(forwarded[0]),
      data: MOVED,
      error: MOVED_ROW_UNREADABLE,
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(revalidate).toHaveBeenCalledOnce();
  const [, reread, , refetchAll] = revalidate.mock.lastCall ?? [];
  expect(refetchAll).toBe(true);
  expect(reread && mutationTraceParentOf(reread)).toBe(attemptTrace);
});

it.each([true, false])(
  'delivers the optional Trash snapshot before forwarding the mutation: %s',
  async (withSnapshot) => {
    const { runner, forwarded } = fixture();
    const receipts: unknown[] = [];
    const forwardCounts: number[] = [];
    const source = operation(SetEmailThreadFolderStatesDocument, {
      input: { field: 'TRASHED', value: true, threadIds: ['thread'] },
    });
    const op = makeOperation('mutation', source, {
      ...source.context,
      ...optimisticMutationContext(
        {},
        {
          onEnqueued: (receipt) => {
            receipts.push(receipt);
            forwardCounts.push(forwarded.length);
          },
        }
      ),
    });
    const queued = enqueue(op, '1');
    const snapshot = { generation: 'generation', records: [] };
    if (withSnapshot) queued.emailTrashRestore = snapshot;
    await runner.admit(op, queued, runner.epoch());
    expect(receipts).toEqual([
      {
        transactionId: '1',
        ...(withSnapshot ? { emailTrashRestore: snapshot } : {}),
      },
    ]);
    expect(forwardCounts).toEqual([0]);
    expect(forwarded).toHaveLength(1);
    runner.dispose();
  }
);

it('leaves a live write with nothing to render to its caller', async () => {
  const { runner, forwarded, revalidate } = fixture();
  const op = moveOperation();
  await runner.admit(op, enqueue(op, '1'), runner.epoch());
  await runner.settle(
    { operation: forwarded[0], data: MOVED, stale: false, hasNext: false },
    queueAttemptOf(forwarded[0])!
  );
  expect(revalidate).toHaveBeenCalledWith([], expect.anything(), [], false);
});

it('reads every list again when a kept response without its rows commits later', async () => {
  const { telemetry, run, attemptTrace } = recordingTelemetry();
  const { runner, forwarded, commit, host, revalidate } = fixture({
    mutationQueueTelemetry: telemetry,
  });
  commit.mockRejectedValueOnce(new Error('native commit lost'));
  const op = moveOperation();
  const queued = enqueue(op, '1');
  await runner.admit(op, queued, runner.epoch());
  await runner.settle(
    {
      operation: forwarded[0],
      data: MOVED,
      error: MOVED_ROW_UNREADABLE,
      stale: false,
      hasNext: false,
    },
    queueAttemptOf(forwarded[0])!
  );
  expect(revalidate).not.toHaveBeenCalled();
  if (queued.initialClaim.kind !== 'claimed') throw new Error('Missing claim');
  vi.spyOn(host, 'claimNextMutation').mockResolvedValue({
    ...queued.initialClaim.mutation,
    leaseGeneration: '2',
    clientMetadata: {
      admissionTraceparent:
        '00-0123456789abcdef0123456789abcdef-0123456789abcdef-01',
    },
  });
  runner.start();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(commit).toHaveBeenCalledTimes(2);
  expect(forwarded).toHaveLength(1);
  expect(run).toHaveBeenCalledWith(
    expect.any(Function),
    expect.objectContaining({ run: expect.any(Function) })
  );
  expect(revalidate).toHaveBeenCalledWith([], expect.anything(), [], true);
  const [, reread] = revalidate.mock.lastCall ?? [];
  expect(reread && mutationTraceParentOf(reread)).toBe(attemptTrace);
});

import { UNKNOWN_CACHE_GENERATION } from '@graphql-cache/generation-mirror';
import type { CacheHost } from '@graphql-cache/host/types';
import {
  parseCacheRevision,
  type ReadRecordsByKeysResult,
} from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import { trace } from '@opentelemetry/api';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import {
  createClient,
  type Exchange,
  makeErrorResult,
  makeResult,
  type OperationResult,
} from '@urql/core';
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import {
  filter,
  makeSubject,
  map,
  merge,
  mergeMap,
  pipe,
  share,
  subscribe,
} from 'wonka';
import {
  createEmailRestoreDeletionExchange,
  deferEmailThreadDeletions,
} from './email-restore-deletions';
import { SoupUpdatesDocument } from './graphql/generated/graphql';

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

const KEY = 'GraphqlSoupEmailThread:one';

type Thread = {
  __typename: string;
  id: string;
  inboxVisible: boolean;
  mailAllPreview: { __typename: string; id: string } | null;
  mailDraftPreview: null;
  mailSentPreview: null;
};

const IN_INBOX: Thread = {
  __typename: 'GraphqlSoupEmailThread',
  id: 'one',
  inboxVisible: true,
  mailAllPreview: { __typename: 'GraphqlMailPreviewMessage', id: 'message' },
  mailDraftPreview: null,
  mailSentPreview: null,
};
const IN_TRASH: Thread = {
  ...IN_INBOX,
  inboxVisible: false,
  mailAllPreview: null,
};

const deletion = (id: string) => ({
  __typename: 'GraphqlCacheDeletion',
  graphqlTypeName: 'GraphqlSoupEmailThread',
  entityId: id,
});
const update = (id: string) => ({
  __typename: 'SoupUpdated',
  item: { __typename: 'GraphqlSoupEmailThread', id },
});

type Frame = {
  data: { soupUpdates: unknown[] };
  errors?: { message: string }[];
  extensions?: Record<string, unknown>;
};

type Recheck = {
  /** What the re-read answers; undefined fails it. */
  soupEntity?: Thread | null;
  /** The thread as the cache holds it after the re-read. */
  cached?: Thread;
  /** The session the subscription was sent under. */
  generation?: string;
  /** The socket frame that carries the Trash's deletion of 'one'. */
  frame?: Frame;
};

/** A restore answered for 'one'; the Trash's deletion of it arrives on the
 * socket. What the subscriber is handed, and how the recheck ended. */
async function deliver({
  soupEntity,
  cached,
  generation = UNKNOWN_CACHE_GENERATION,
  frame = { data: { soupUpdates: [deletion('one'), update('two')] } },
}: Recheck) {
  const host: Pick<CacheHost, 'readRecordsByKeys'> = {
    readRecordsByKeys: async (): Promise<ReadRecordsByKeysResult> => ({
      revision: parseCacheRevision('1'),
      records: cached ? [{ recordKey: KEY, record: cached }] : [],
    }),
  };
  const frames = makeSubject<Frame>();
  const transport: Exchange = () => (operations$) => {
    const operations = pipe(operations$, share);
    return merge([
      pipe(
        operations,
        filter((operation) => operation.kind === 'query'),
        map((operation) =>
          soupEntity === undefined
            ? makeErrorResult(operation, new Error('offline'))
            : makeResult(operation, {
                data: { user: { id: 'user', soupEntity } },
              })
        )
      ),
      pipe(
        operations,
        filter((operation) => operation.kind === 'subscription'),
        mergeMap((operation) =>
          pipe(
            frames.source,
            map((payload) => makeResult(operation, payload))
          )
        )
      ),
    ]);
  };
  const client = createClient({
    url: 'http://localhost/graphql',
    exchanges: [createEmailRestoreDeletionExchange(host), transport],
  });
  const delivered: OperationResult[] = [];
  const { unsubscribe } = pipe(
    client.subscription(
      SoupUpdatesDocument,
      {},
      { cacheSessionGeneration: generation }
    ),
    subscribe((result) => delivered.push(result))
  );
  frames.next(frame);
  await vi.waitFor(() =>
    expect(exporter.getFinishedSpans().map((span) => span.name)).toContain(
      'email.trash.deletion_recheck'
    )
  );
  unsubscribe();
  const [span] = exporter.getFinishedSpans();
  return {
    delivered: delivered.map((result) => ({
      soupUpdates: result.data?.soupUpdates,
      failed: result.error !== undefined,
      stamp: result.extensions?.cacheSessionGeneration,
    })),
    outcome: span.attributes['email.deletion_recheck.outcome'],
  };
}

const updateOfTwo = { soupUpdates: [update('two')], failed: false };

describe('createEmailRestoreDeletionExchange', () => {
  let stopDeferring = () => {};
  beforeEach(() => {
    stopDeferring = deferEmailThreadDeletions((threadId, recheck) => {
      if (threadId !== 'one') return false;
      recheck();
      return true;
    });
  });
  afterEach(() => {
    stopDeferring();
    exporter.reset();
  });

  it('keeps the deletion from the cache and keeps a thread its re-read shows in Mail', async () => {
    expect(await deliver({ soupEntity: IN_INBOX, cached: IN_INBOX })).toEqual({
      delivered: [updateOfTwo],
      outcome: 'kept',
    });
  });

  it.each([
    ['is gone', { soupEntity: null }],
    ['is out of Mail', { soupEntity: IN_TRASH, cached: IN_TRASH }],
  ])(
    'passes the deletion on when the re-read finds the thread %s',
    async (_case, read) => {
      expect(await deliver(read)).toEqual({
        delivered: [
          updateOfTwo,
          { soupUpdates: [deletion('one')], failed: false },
        ],
        outcome: 'deleted',
      });
    }
  );

  it.each([
    ['the re-read fails', {}],
    ['the session changed', { soupEntity: null, generation: 'old' }],
  ])('drops the deletion when %s', async (_case, read) => {
    expect(await deliver(read)).toEqual({
      delivered: [updateOfTwo],
      outcome: 'unread',
    });
  });

  it('passes the deletion on under the session stamp of the frame that carried it', async () => {
    const stamp = UNKNOWN_CACHE_GENERATION;
    expect(
      await deliver({
        soupEntity: null,
        generation: 'old',
        frame: {
          data: { soupUpdates: [deletion('one'), update('two')] },
          extensions: { cacheSessionGeneration: stamp },
        },
      })
    ).toEqual({
      delivered: [
        { ...updateOfTwo, stamp },
        { soupUpdates: [deletion('one')], failed: false, stamp },
      ],
      outcome: 'deleted',
    });
  });

  it('leaves the deletion to a later restore of the thread that has not been answered yet', async () => {
    const pending: (() => void)[] = [];
    const stopLater = deferEmailThreadDeletions((threadId, recheck) => {
      if (threadId !== 'one') return false;
      pending.push(recheck);
      return true;
    });
    try {
      expect(await deliver({ soupEntity: null })).toEqual({
        delivered: [updateOfTwo],
        outcome: 'deferred',
      });
      expect(pending).toHaveLength(1);
    } finally {
      stopLater();
    }
  });

  it('hands on the error of a frame that held only the deferred deletion', async () => {
    expect(
      await deliver({
        soupEntity: IN_INBOX,
        cached: IN_INBOX,
        frame: {
          data: { soupUpdates: [deletion('one')] },
          errors: [{ message: 'subscriber fell behind' }],
        },
      })
    ).toEqual({
      delivered: [{ soupUpdates: [], failed: true }],
      outcome: 'kept',
    });
  });
});

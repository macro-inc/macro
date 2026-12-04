import { UNKNOWN_CACHE_GENERATION } from '@graphql-cache/generation-mirror';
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
/** The Trash's update of 'one', read from the primary before the restore
 * committed. */
const outOfInbox = {
  __typename: 'SoupUpdated',
  item: {
    __typename: 'GraphqlSoupEmailThread',
    id: 'one',
    inboxVisible: false,
  },
};

type Frame = {
  data: { soupUpdates: unknown[] };
  errors?: { message: string }[];
  extensions?: Record<string, unknown>;
};

type Recheck = {
  /** What the re-read answers; undefined fails it. */
  soupEntity?: Thread | null;
  /** The session the subscription was sent under. */
  generation?: string;
  /** The socket frame that carries the Trash's deletion of 'one'. */
  frame?: Frame;
};

/** A restore answered for 'one'; the Trash's deletion of it arrives on the
 * socket. What the subscriber is handed, and how the recheck ended. */
async function deliver({
  soupEntity,
  generation = UNKNOWN_CACHE_GENERATION,
  frame = { data: { soupUpdates: [deletion('one'), update('two')] } },
}: Recheck) {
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
    exchanges: [createEmailRestoreDeletionExchange(), transport],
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
    patch: span.attributes['email.deletion_recheck.patch'],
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

  // The cache is not read: in a busy one, the Trash's own late writes can
  // land between the answer and a read of it.
  it.each([
    ['in Inbox', IN_INBOX],
    [
      'in Mail by a preview alone',
      { ...IN_TRASH, mailAllPreview: IN_INBOX.mailAllPreview },
    ],
  ])(
    'keeps the deletion from the cache when the re-read from the primary shows the thread %s',
    async (_case, soupEntity) => {
      expect(await deliver({ soupEntity })).toEqual({
        delivered: [updateOfTwo],
        outcome: 'kept',
        patch: 'deletion',
      });
    }
  );

  it.each([
    ['is gone', { soupEntity: null }],
    ['is out of Mail', { soupEntity: IN_TRASH }],
  ])(
    'passes the deletion on when the re-read finds the thread %s',
    async (_case, read) => {
      expect(await deliver(read)).toEqual({
        delivered: [
          updateOfTwo,
          { soupUpdates: [deletion('one')], failed: false },
        ],
        outcome: 'deleted',
        patch: 'deletion',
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
      patch: 'deletion',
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
      patch: 'deletion',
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
        patch: 'deletion',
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
        frame: {
          data: { soupUpdates: [deletion('one')] },
          errors: [{ message: 'subscriber fell behind' }],
        },
      })
    ).toEqual({
      delivered: [{ soupUpdates: [], failed: true }],
      outcome: 'kept',
      patch: 'deletion',
    });
  });

  it("keeps the Trash's late update out of the Inbox from the cache when the primary shows the thread in Mail", async () => {
    expect(
      await deliver({
        soupEntity: IN_INBOX,
        frame: { data: { soupUpdates: [outOfInbox, update('two')] } },
      })
    ).toEqual({
      delivered: [updateOfTwo],
      outcome: 'kept',
      patch: 'update',
    });
  });

  it('passes an update out of the Inbox on when the primary shows the thread out of Mail', async () => {
    expect(
      await deliver({
        soupEntity: IN_TRASH,
        frame: { data: { soupUpdates: [outOfInbox, update('two')] } },
      })
    ).toEqual({
      delivered: [updateOfTwo, { soupUpdates: [outOfInbox], failed: false }],
      outcome: 'deleted',
      patch: 'update',
    });
  });
});

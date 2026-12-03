import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { optimisticResolversExchange } from '@graphql-cache/exchange/optimistic-resolvers';
import type { CacheHost } from '@graphql-cache/host/types';
import type { MutationSettlement } from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import { createEmailMailboxEffectsExchange } from '@service-storage/email-mailbox-effects-exchange';
import {
  createEmailRestoreDeletionExchange,
  emailTrashRereadLeftToRestore,
} from '@service-storage/email-restore-deletions';
import { shouldRetryGraphqlMutation } from '@service-storage/graphql-mutation-retry';
import { type Client, createClient, fetchExchange } from '@urql/core';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { soupOptimisticResolvers } from '../optimistic-resolvers';
import {
  emailTrashRestorePoint,
  setEmailMailboxFolderStates,
} from './mailbox-state';
import { createQueue } from './tests/draft-sync-queue';
import {
  emailFolderWrite,
  pendingEmailTrashKeys,
  restoredEmailKeys,
} from './trash-visibility';
import { rememberEmailUndo, replayEmailUndos } from './undo-intents';

const world = vi.hoisted(() => ({
  client: undefined as Client | undefined,
  host: undefined as CacheHost | undefined,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => world.client,
  getGraphqlCacheHost: () => world.host,
}));

vi.mock('../auth/account-scope', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../auth/account-scope')>()),
  currentQueryAccount: () => ({ userId: ACCOUNT, session: 0 }),
}));

vi.mock('@app/lib/urql-solid/authorization', () => ({
  crmSnapshotAuthorization: () => ({ epoch: 'epoch-1', paused: false }),
}));

// One mounted inbox the cache cannot keep current: each Mail write reads it
// again once it commits.
vi.mock('../soup/graphql/active-queries', async () => {
  const { SoupDocument } = await import(
    '@service-storage/graphql/generated/graphql'
  );
  return {
    getActiveGraphqlSoupRevalidations: () => [
      { document: SoupDocument, variables: { input: { limit: 20 } } },
    ],
    refreshActiveGraphqlSoupQueries: async () => {},
    shownGraphqlSoupRecord: () => undefined,
  };
});

const ACCOUNT = 'owner';

type Request = {
  operation: string;
  value?: boolean;
  threadIds?: string[];
  answer: () => void;
};

/** The server: holds every answer until the test releases it. */
function createServer() {
  const requests: Request[] = [];
  const fetch: typeof globalThis.fetch = async (_url, init) => {
    const body = JSON.parse(String(init?.body));
    const input = body.variables?.input;
    let answer!: () => void;
    const answered = new Promise<void>((resolve) => {
      answer = resolve;
    });
    requests.push({
      operation: body.operationName,
      value: input?.value,
      threadIds: input?.threadIds,
      answer,
    });
    await answered;
    const data =
      body.operationName === 'SetEmailThreadFolderStates'
        ? {
            setEmailThreadFolderStates: input.threadIds.map(
              (threadId: string) => ({
                threadId,
                error: null,
                effect: {
                  __typename: 'GraphqlSoupEmailThread',
                  id: threadId,
                  inboxVisible: !input.value,
                },
              })
            ),
          }
        : { user: null };
    return new Response(JSON.stringify({ data }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  };
  const folderWrites = () =>
    requests
      .filter((request) => request.operation === 'SetEmailThreadFolderStates')
      .map(({ value, threadIds }) => ({ value, threadIds }));
  const inboxReads = () =>
    requests.filter((request) => request.operation === 'Soup').length;
  /** Answers the oldest request still waiting, once it has been sent. */
  const answerNext = async () => {
    const waiting = requests.filter(
      (request) => !answeredRequests.has(request)
    );
    await vi.waitFor(() => expect(waiting.length).toBeGreaterThan(0));
    const next = requests.find((request) => !answeredRequests.has(request))!;
    answeredRequests.add(next);
    next.answer();
  };
  const answeredRequests = new Set<Request>();
  const answerAll = () => {
    for (const request of requests) {
      answeredRequests.add(request);
      request.answer();
    }
  };
  return { fetch, requests, folderWrites, inboxReads, answerNext, answerAll };
}

/** `lateSettlements`: the worker broadcasts a settlement apart from its
 * reply to the commit, so the reply can come first. */
function createWorld({ lateSettlements = false } = {}) {
  const queue = createQueue(() => {});
  const connected = queue.connect({ alive: true });
  const host: CacheHost = lateSettlements
    ? {
        ...connected,
        onMutationSettled: (listener) =>
          connected.onMutationSettled((settlement) => {
            setTimeout(() => listener(settlement), 0);
          }),
      }
    : connected;
  const server = createServer();
  const settlements: MutationSettlement[] = [];
  host.onMutationSettled((settlement) => settlements.push(settlement));
  const client = createClient({
    url: 'http://storage.test/graphql',
    preferGetMethod: false,
    fetch: server.fetch,
    exchanges: [
      optimisticResolversExchange(soupOptimisticResolvers),
      normalizedCacheExchange(host, {
        shouldRetryMutation: shouldRetryGraphqlMutation,
        delegateRevalidation: (_client, _query, _trace, mutation) =>
          emailTrashRereadLeftToRestore(mutation),
      }),
      createEmailRestoreDeletionExchange(),
      createEmailMailboxEffectsExchange(host),
      fetchExchange,
    ],
  });
  world.client = client;
  world.host = host;
  /** Lets every answer through until the queue is empty. */
  const drain = async () => {
    await vi.waitFor(() => {
      server.answerAll();
      expect(queue.entries).toEqual([]);
      expect(
        server.requests.filter((request) => request.operation === 'Soup').length
      ).toBeGreaterThan(0);
    });
    server.answerAll();
  };
  return { queue, server, settlements, drain };
}

const trashed = (id: string) =>
  pendingEmailTrashKeys().has(`GraphqlSoupEmailThread:${id}`);
const restored = (id: string) =>
  restoredEmailKeys().has(`GraphqlSoupEmailThread:${id}`);

afterEach(() => {
  world.client = undefined;
  world.host = undefined;
  localStorage.clear();
  vi.restoreAllMocks();
});

describe('Undo of a Trash the cache queued', () => {
  it('cancels a Trash the queue has not sent, so it never reaches the server', async () => {
    const { queue, server, settlements, drain } = createWorld();
    const errors = vi.spyOn(Telemetry, 'error');
    // Another Mail write is in flight at the head of the queue.
    const ahead = setEmailMailboxFolderStates(['ahead'], 'TRASHED', true);
    await vi.waitFor(() =>
      expect(server.folderWrites()).toEqual([
        { value: true, threadIds: ['ahead'] },
      ])
    );

    const restorePoint = emailTrashRestorePoint();
    let dispatched = false;
    const trash = await setEmailMailboxFolderStates(['one'], 'TRASHED', true, {
      restorePoint,
      onDispatched: () => {
        dispatched = true;
      },
    });
    expect(dispatched).toBe(true);
    expect(trash).toEqual([{ status: 'fulfilled', value: undefined }]);
    expect(trashed('one')).toBe(true);
    const [, waiting] = queue.entries;
    expect(waiting.args.variables).toMatchObject({
      input: { threadIds: ['one'], value: true },
    });

    const onRestoreRefused = vi.fn();
    const restore = await setEmailMailboxFolderStates(
      ['one'],
      'TRASHED',
      false,
      { restorePoint, replaceTrash: true, onRestoreRefused }
    );
    expect(restore).toEqual([{ status: 'fulfilled', value: undefined }]);
    // The restore took the Trash's place in the queue, under its uuid.
    expect(queue.entries).toHaveLength(2);
    expect(queue.entries[1].args.uuid).toBe(waiting.args.uuid);
    expect(queue.entries[1].args.variables).toMatchObject({
      input: { threadIds: ['one'], value: false },
    });
    expect(settlements).toContainEqual({
      transactionId: waiting.transactionId,
      mutationUuid: waiting.args.uuid,
      status: 'superseded',
      replacementTransactionId: queue.entries[1].transactionId,
    });
    // The cancelled Trash neither failed nor went through, and its
    // settlement is not the restore's.
    expect(trashed('one')).toBe(false);
    expect(restored('one')).toBe(true);

    await drain();
    await ahead;
    expect(server.folderWrites()).toEqual([
      { value: true, threadIds: ['ahead'] },
      { value: false, threadIds: ['one'] },
    ]);
    expect(onRestoreRefused).not.toHaveBeenCalled();
    expect(errors).not.toHaveBeenCalled();
  });

  it('queues the restore behind a Trash already sent, and reads the lists after the restore', async () => {
    const { queue, server, settlements, drain } = createWorld({
      lateSettlements: true,
    });
    const restorePoint = emailTrashRestorePoint();
    let dispatched!: () => void;
    const sent = new Promise<void>((resolve) => {
      dispatched = resolve;
    });
    const trash = setEmailMailboxFolderStates(['two'], 'TRASHED', true, {
      restorePoint,
      onDispatched: dispatched,
    });
    await sent;
    await vi.waitFor(() =>
      expect(server.folderWrites()).toEqual([
        { value: true, threadIds: ['two'] },
      ])
    );
    const [inFlight] = queue.entries;

    const restore = setEmailMailboxFolderStates(['two'], 'TRASHED', false, {
      restorePoint,
      replaceTrash: true,
    });
    await vi.waitFor(() => expect(queue.entries).toHaveLength(2));
    expect(queue.entries[1].args.uuid).toBe(inFlight.args.uuid);

    // The Trash is answered: it went through, under the same uuid as the
    // restore queued behind it.
    await server.answerNext();
    await expect(trash).resolves.toEqual([
      { status: 'fulfilled', value: undefined },
    ]);
    await vi.waitFor(() =>
      expect(settlements).toContainEqual(
        expect.objectContaining({
          transactionId: inFlight.transactionId,
          status: 'superseded',
        })
      )
    );
    // The Trash's answer and settlement are not the restore's.
    expect(restored('two')).toBe(true);
    // Its re-read of the lists is left to the restore.
    await vi.waitFor(() =>
      expect(server.folderWrites()).toEqual([
        { value: true, threadIds: ['two'] },
        { value: false, threadIds: ['two'] },
      ])
    );
    expect(server.inboxReads()).toBe(0);

    await drain();
    await expect(restore).resolves.toEqual([
      { status: 'fulfilled', value: undefined },
    ]);
    expect(server.inboxReads()).toBe(1);
  });
});

describe('An Undo whose tab closed before its restore was queued', () => {
  /** Undo on a page that closes before it queues the restore. */
  async function undoThenClose(threadId: string) {
    const restorePoint = emailTrashRestorePoint();
    const trash = setEmailMailboxFolderStates([threadId], 'TRASHED', true, {
      restorePoint,
    });
    const intent = rememberEmailUndo(restorePoint);
    return { trash, intent };
  }

  it('drops a Trash the queue still holds, so it never reaches the server', async () => {
    const { queue, server, drain } = createWorld();
    const ahead = setEmailMailboxFolderStates(['ahead'], 'TRASHED', true);
    await vi.waitFor(() => expect(server.folderWrites()).toHaveLength(1));
    const { trash, intent } = await undoThenClose('four');
    await trash;
    intent.queued();
    const [, left] = queue.entries;

    await replayEmailUndos(ACCOUNT);
    expect(queue.entries).toHaveLength(2);
    expect(queue.entries[1].args.uuid).toBe(left.args.uuid);
    expect(queue.entries[1].args.variables).toMatchObject({
      input: { threadIds: ['four'], value: false },
    });

    await drain();
    await ahead;
    expect(server.folderWrites()).toEqual([
      { value: true, threadIds: ['ahead'] },
      { value: false, threadIds: ['four'] },
    ]);
    // The next start has nothing left to replay.
    await replayEmailUndos(ACCOUNT);
    expect(server.folderWrites()).toHaveLength(2);
  });

  it('restores a Trash that was sent before the tab closed', async () => {
    const { server, drain } = createWorld();
    const { trash, intent } = await undoThenClose('five');
    await vi.waitFor(() => expect(server.folderWrites()).toHaveLength(1));
    intent.queued();
    await drain();
    await trash;

    // The restore is the queue's head: it waits for its answer.
    const replay = replayEmailUndos(ACCOUNT);
    await vi.waitFor(() => expect(server.folderWrites()).toHaveLength(2));
    await drain();
    await replay;
    expect(server.folderWrites()).toEqual([
      { value: true, threadIds: ['five'] },
      { value: false, threadIds: ['five'] },
    ]);
  });

  it('leaves a Trash that never reached the queue', async () => {
    const { server } = createWorld();
    const restorePoint = emailTrashRestorePoint();
    restorePoint.trashes.push({
      write: emailFolderWrite(),
      threadIds: ['six'],
    });
    rememberEmailUndo(restorePoint).queued();

    await replayEmailUndos(ACCOUNT);
    expect(server.requests).toEqual([]);
  });

  it('forgets an Undo once its restore is queued', async () => {
    const { server, drain } = createWorld();
    const { trash, intent } = await undoThenClose('seven');
    await vi.waitFor(() => expect(server.folderWrites()).toHaveLength(1));
    intent.queued();
    intent.forget();
    await drain();
    await trash;

    await replayEmailUndos(ACCOUNT);
    expect(server.folderWrites()).toEqual([
      { value: true, threadIds: ['seven'] },
    ]);
  });
});

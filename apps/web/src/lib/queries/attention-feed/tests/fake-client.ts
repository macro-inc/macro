import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import {
  type AnyVariables,
  type Client,
  CombinedError,
  createRequest,
  type DocumentInput,
  type GraphQLRequest,
  makeOperation,
  type Operation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { makeSubject } from 'wonka';

function operationName(query: unknown): string {
  const doc = query as {
    definitions?: Array<{ kind: string; name?: { value: string } }>;
  };
  const op = doc.definitions?.find((d) => d.kind === 'OperationDefinition');
  return op?.name?.value ?? 'anonymous';
}

export type FakeQuery = {
  variables: Record<string, unknown>;
  context: Partial<OperationContext>;
  /** Answer the read; the cache holds this data from then on. */
  resolve(data: unknown): void;
  /** Hand the query a result without touching the cache, as a reread does. */
  emit(data: unknown): void;
};

export type FakeSubscription = {
  variables: Record<string, unknown>;
  next(data: unknown): void;
  fail(message: string): void;
};

export type FakeMutation = {
  name: string;
  variables: Record<string, unknown>;
};

export type FakeCacheWrite = {
  generation?: string;
  variables: Record<string, unknown>;
  data: unknown;
};

const variablesKey = (variables: unknown) => JSON.stringify(variables ?? {});

/**
 * A urql client for an attention feed: queries stay pending until answered,
 * subscriptions are driven by the test, and mutations and one-shot reads
 * (`client.query`) answer from `mutationData` keyed by operation name; a
 * function there is called with the variables. Its `host` stands in for the
 * normalized cache: reads answer with each page's latest data, and a write
 * re-emits the page to its query the way a cache reread does. `lagRereads`
 * holds those rereads back, as a busy cache does; `deliverReread` runs the
 * oldest, which reads the page as the cache holds it then. `holdWrites`
 * keeps cache writes waiting until `releaseWrites`; `forgetPages` empties the
 * cache, as an evicted page does.
 */
export function createFakeAttentionFeedClient(
  mutationData: Record<string, unknown> = {}
) {
  const queries: FakeQuery[] = [];
  const subscriptions: FakeSubscription[] = [];
  const mutations: FakeMutation[] = [];
  const reads: FakeMutation[] = [];
  const writes: FakeCacheWrite[] = [];
  const cached = new Map<string, unknown>();
  let lagging: (() => void)[] | undefined;
  let writesHeld: Promise<void> | undefined;
  let releaseHeldWrites = () => {};

  const executeQuery = <D, V extends AnyVariables>(
    request: GraphQLRequest<D, V>,
    context: Partial<OperationContext> = {}
  ) => {
    const subject = makeSubject<OperationResult<D, V>>();
    const operation = { kind: 'query', context } as Operation<D, V>;
    const variables = (request.variables ?? {}) as Record<string, unknown>;
    queries.push({
      variables,
      context,
      resolve: (data) => {
        cached.set(variablesKey(variables), data);
        subject.next({ operation, data } as OperationResult<D, V>);
      },
      emit: (data) =>
        subject.next({ operation, data } as OperationResult<D, V>),
    });
    return subject.source;
  };

  const subscription = (
    query: DocumentInput,
    variables: Record<string, unknown>
  ) => {
    const subject = makeSubject<OperationResult>();
    const operation = makeOperation(
      'subscription',
      createRequest(query, variables),
      {
        url: 'http://test',
        requestPolicy: 'network-only',
        cacheSessionGeneration: cacheSessionGeneration.capture(),
      }
    );
    subscriptions.push({
      variables,
      next: (data) => subject.next({ operation, data } as OperationResult),
      fail: (message) =>
        subject.next({
          operation,
          error: new CombinedError({ graphQLErrors: [message] }),
        } as OperationResult),
    });
    void query;
    return subject.source;
  };

  const answer = async (name: string, variables: Record<string, unknown>) => {
    const data = mutationData[name];
    return {
      data: await (typeof data === 'function' ? data(variables) : data),
    };
  };

  const mutation = (query: unknown, variables: Record<string, unknown>) => {
    const name = operationName(query);
    mutations.push({ name, variables });
    return { toPromise: () => answer(name, variables) };
  };

  // A one-shot read, apart from the paged queries a test answers by hand.
  const query = (document: unknown, variables: Record<string, unknown>) => {
    const name = operationName(document);
    reads.push({ name, variables });
    return { toPromise: () => answer(name, variables) };
  };

  const host = {
    readQuery: async (args: { variables?: Record<string, unknown> }) => {
      const key = variablesKey(args.variables);
      return cached.has(key)
        ? { kind: 'hit' as const, data: cached.get(key) }
        : { kind: 'miss' as const };
    },
    writeQuery: async (args: {
      generation?: string;
      variables?: Record<string, unknown>;
      data: unknown;
    }) => {
      const variables = args.variables ?? {};
      await writesHeld;
      writes.push({ variables, data: args.data, generation: args.generation });
      const key = variablesKey(variables);
      cached.set(key, args.data);
      const reread = () =>
        queries
          .filter((query) => variablesKey(query.variables) === key)
          .at(-1)
          ?.emit(cached.get(key));
      if (lagging) lagging.push(reread);
      else reread();
      return {};
    },
  } as unknown as Pick<CacheHost, 'readQuery' | 'writeQuery'>;

  const lagRereads = () => {
    lagging ??= [];
  };
  const forgetPages = () => cached.clear();
  const holdWrites = () => {
    writesHeld ??= new Promise<void>((resolve) => {
      releaseHeldWrites = resolve;
    });
  };
  const releaseWrites = () => {
    writesHeld = undefined;
    releaseHeldWrites();
  };
  const deliverReread = () => {
    lagging?.shift()?.();
  };

  const client = {
    executeQuery,
    subscription,
    mutation,
    query,
  } as unknown as Client;
  return {
    client,
    host,
    queries,
    subscriptions,
    mutations,
    reads,
    writes,
    lagRereads,
    deliverReread,
    holdWrites,
    releaseWrites,
    forgetPages,
  };
}

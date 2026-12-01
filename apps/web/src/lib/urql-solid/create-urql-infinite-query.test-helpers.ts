import {
  type NormalizedCacheResultMetadata,
  withResultMetadata,
} from '@graphql-cache/exchange/cache-result-metadata';
import { networkRevalidationExchange } from '@graphql-cache/exchange/network-revalidation-exchange';
import {
  type Client,
  CombinedError,
  createClient,
  type GraphQLRequest,
  gql,
  type Operation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { empty, fromPromise, makeSubject, mergeMap, onEnd, pipe } from 'wonka';

export type Page = {
  values: string[];
  nextCursor: string | null;
};
export type Variables = { cursor: string | null };

type FakeExecution = {
  variables: Variables;
  context: Partial<OperationContext>;
  next(data: Page): void;
  /** Answers with data and an error together, as a partial response does. */
  partial(data: Page, error: CombinedError): void;
  fail(error: CombinedError): void;
  /**
   * A reply with no data and no error, one part of a streamed reply, or a
   * reply marked stale, from where the cache exchange says it came.
   */
  reply(
    data: Page | null,
    part?: {
      hasNext?: boolean;
      stale?: boolean;
      source?: NormalizedCacheResultMetadata['source'];
    }
  ): void;
  /** Ends the request with no result. */
  complete(): void;
  readonly unsubscribed: boolean;
};

export function makeFakeClient(): {
  client: Client;
  executions: FakeExecution[];
  /** Resolves once `count` requests went out. */
  executed(count: number): Promise<void>;
} {
  const executions: FakeExecution[] = [];
  const waiting: Array<{ count: number; resolve: () => void }> = [];
  const execute = (
    request: GraphQLRequest<Page, Variables>,
    context: Partial<OperationContext>
  ) => {
    const subject = makeSubject<OperationResult<Page, Variables>>();
    let unsubscribed = false;
    const operation = {
      kind: 'query',
      context,
    } as Operation<Page, Variables>;
    executions.push({
      variables: request.variables,
      context,
      next: (data) =>
        subject.next({ operation, data } as OperationResult<Page, Variables>),
      partial: (data, error) =>
        subject.next({ operation, data, error } as OperationResult<
          Page,
          Variables
        >),
      fail: (error) =>
        subject.next({ operation, error } as OperationResult<Page, Variables>),
      reply: (data, part) => {
        const result = {
          operation,
          data,
          hasNext: part?.hasNext ?? false,
          stale: part?.stale ?? false,
        } as OperationResult<Page, Variables>;
        subject.next(
          part?.source
            ? (withResultMetadata(result, {
                source: part.source,
              }) as OperationResult<Page, Variables>)
            : result
        );
      },
      complete: () => subject.complete(),
      get unsubscribed() {
        return unsubscribed;
      },
    });
    for (const waiter of waiting)
      if (executions.length >= waiter.count) waiter.resolve();
    return pipe(
      subject.source,
      onEnd(() => {
        unsubscribed = true;
      })
    );
  };

  return {
    executions,
    executed: (count) =>
      new Promise<void>((resolve) => {
        if (executions.length >= count) resolve();
        else waiting.push({ count, resolve });
      }),
    client: {
      executeQuery: execute,
    } as unknown as Client,
  };
}

export const DOCUMENT = gql`
  query Page($cursor: String) {
    page(cursor: $cursor)
  }
`;

/** Disposes every query a test mounted; each test file calls it after each test. */
export const disposals: Array<() => void> = [];
export function disposeAll() {
  for (const dispose of disposals.splice(0)) dispose();
}

export const LIST = gql`
  query List($cursor: String) {
    page(cursor: $cursor)
  }
`;
export const ARCHIVE = gql`
  mutation Archive {
    archive
  }
`;

/** A server listing `rows` two at a time, after the row named by a cursor. */
export function serve(
  rows: string[],
  {
    failReadsAfterWrite = false,
    onRead,
  }: {
    failReadsAfterWrite?: boolean;
    onRead?: (operation: Operation) => void;
  } = {}
) {
  const reads: (string | null)[] = [];
  let written = false;
  const client = createClient({
    url: 'http://test/graphql',
    exchanges: [
      networkRevalidationExchange(),
      () => (operations$) =>
        pipe(
          operations$,
          mergeMap((operation) => {
            if (operation.kind === 'teardown') return empty;
            if (operation.kind === 'mutation') {
              rows.shift();
              written = true;
            }
            if (operation.kind === 'query' && failReadsAfterWrite && written)
              return fromPromise(
                Promise.resolve({
                  operation,
                  error: new CombinedError({
                    networkError: new Error('offline'),
                  }),
                  stale: false,
                  hasNext: false,
                } as OperationResult)
              );
            const cursor: string | null = operation.variables?.cursor ?? null;
            if (operation.kind === 'query') {
              reads.push(cursor);
              onRead?.(operation);
            }
            const start = cursor === null ? 0 : rows.indexOf(cursor) + 1;
            const values = rows.slice(start, start + 2);
            const data =
              operation.kind === 'mutation'
                ? { archive: true }
                : {
                    page: {
                      values,
                      nextCursor:
                        start + 2 < rows.length ? values.at(-1) : null,
                    },
                  };
            return fromPromise(
              Promise.resolve({
                operation,
                data,
                stale: false,
                hasNext: false,
              } as OperationResult)
            );
          })
        ),
    ],
  });
  return { client, reads };
}

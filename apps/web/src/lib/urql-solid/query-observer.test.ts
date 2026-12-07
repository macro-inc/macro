import {
  Client,
  type Exchange,
  gql,
  makeOperation,
  makeResult,
  type Operation,
} from '@urql/core';
import { expect, it } from 'vitest';
import { filter, fromValue, mergeMap, onEnd, pipe, share } from 'wonka';
import { QueryObserver } from './query-observer';

const QUERY = gql`
  query Item($id: String!) {
    item(id: $id) {
      id
    }
  }
`;

/**
 * A client that answers synchronously and tracks the operations it runs. With
 * `endAfterResult`, each answer also tears its operation down right away, so
 * the query's source ends inside `subscribe` too.
 */
function createClient({ endAfterResult = false } = {}) {
  const running = new Set<number>();
  const exchange: Exchange =
    ({ client }) =>
    (operations$) =>
      pipe(
        operations$,
        share,
        filter((operation: Operation) => {
          if (operation.kind === 'teardown') {
            running.delete(operation.key);
            return false;
          }
          running.add(operation.key);
          return true;
        }),
        mergeMap((operation: Operation) =>
          pipe(
            fromValue(
              makeResult(operation, {
                data: {
                  item: { id: operation.variables?.id, __typename: 'Item' },
                },
              })
            ),
            onEnd(() => {
              if (!endAfterResult) return;
              client.reexecuteOperation(
                makeOperation('teardown', operation, operation.context)
              );
            })
          )
        )
      );
  return {
    client: new Client({ url: 'http://test.invalid', exchanges: [exchange] }),
    running,
  };
}

it('tears its operation down when a listener throws on the synchronous first result', () => {
  const { client, running } = createClient();
  const options = { query: QUERY, variables: { id: 'a' } };
  const observer = new QueryObserver(client, options, false);
  let failures = 0;
  observer.subscribe((result) => {
    if (result.data && failures === 0) {
      failures += 1;
      throw new Error('listener failed');
    }
  });

  observer.setOptions(options, client);
  observer.destroy();

  expect(failures).toBe(1);
  expect(running.size).toBe(0);
});

it('fails a refetch whose listener throws when the source also ends inside subscribe', async () => {
  const { client, running } = createClient({ endAfterResult: true });
  const options = { query: QUERY, variables: { id: 'a' } };
  const observer = new QueryObserver(client, options, false);
  let throwOnData = false;
  const errors: unknown[] = [];
  observer.subscribe((result) => {
    if (result.error) errors.push(result.error);
    if (throwOnData && result.data && !result.fetching) {
      throwOnData = false;
      throw new Error('listener failed');
    }
  });
  observer.setOptions(options, client);

  throwOnData = true;
  const refetch = observer.refetch({ throwOnError: true });

  await expect(refetch).rejects.toThrow('listener failed');
  expect(errors).toHaveLength(1);
  expect(running.size).toBe(0);
});

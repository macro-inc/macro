import {
  Client,
  type Exchange,
  gql,
  makeResult,
  type Operation,
} from '@urql/core';
import { expect, it } from 'vitest';
import { filter, map, pipe, share } from 'wonka';
import { QueryObserver } from './query-observer';

const QUERY = gql`
  query Item($id: String!) {
    item(id: $id) {
      id
    }
  }
`;

/** A client that answers synchronously and tracks the operations it runs. */
function createClient() {
  const running = new Set<number>();
  const exchange: Exchange = () => (operations$) =>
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
      map((operation: Operation) =>
        makeResult(operation, {
          data: { item: { id: operation.variables?.id, __typename: 'Item' } },
        })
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

it('tears its operation down when destroyed after a synchronous result', () => {
  const { client, running } = createClient();
  const observer = new QueryObserver(client, {
    query: QUERY,
    variables: { id: 'a' },
  });

  expect(observer.getCurrentResult().data).toEqual({
    item: { id: 'a', __typename: 'Item' },
  });
  observer.destroy();

  expect(running.size).toBe(0);
});

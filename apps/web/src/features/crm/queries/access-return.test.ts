import { QueryClient, QueryObserver } from '@tanstack/query-core';
import { afterEach, expect, it, vi } from 'vitest';
import { readCrmAgainWhenAccessReturns } from './access-return';
import { crmKeys } from './keys';

let client: QueryClient | undefined;
afterEach(() => client?.clear());

it('reads the CRM views on screen again once access returns, once per client', async () => {
  const queries = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  client = queries;
  const listeners: (() => void)[] = [];
  const onAllowedAgain = (listener: () => void) => {
    listeners.push(listener);
    return () => {};
  };
  let answer: unknown[] = [];
  const listPipelines = vi.fn(async () => answer);
  const pipelines = new QueryObserver(queries, {
    queryKey: crmKeys.pipelines('team-1').queryKey,
    queryFn: listPipelines,
    staleTime: 0,
  });
  const stop = pipelines.subscribe(() => {});
  await vi.waitFor(() => expect(pipelines.getCurrentResult().data).toEqual([]));

  readCrmAgainWhenAccessReturns(queries, onAllowedAgain);
  readCrmAgainWhenAccessReturns(queries, onAllowedAgain);
  expect(listeners).toHaveLength(1);

  answer = [{ id: 'pipeline-1' }];
  for (const listener of listeners) listener();
  await vi.waitFor(() =>
    expect(pipelines.getCurrentResult().data).toEqual([{ id: 'pipeline-1' }])
  );
  expect(listPipelines).toHaveBeenCalledTimes(2);
  stop();
});

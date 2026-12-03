import {
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
  prSourceContextQueryKey,
} from '@app/features/block-pr/data/keys';
import type { QueryClient, QueryKey } from '@tanstack/solid-query';

export async function invalidateActivePrQuery(
  client: QueryClient,
  queryKey: QueryKey,
  isCurrent: () => boolean = () => true
): Promise<void> {
  if (!isCurrent()) return;
  await client.cancelQueries({ queryKey });
  if (!isCurrent()) return;
  await client.invalidateQueries({ queryKey, refetchType: 'active' });
}

/** Refresh related live GitHub reads without creating or updating a PR-record cache. */
export async function invalidateActivePrGithubQueries(
  client: QueryClient,
  id: string,
  isCurrent: () => boolean = () => true,
  githubKey?: string,
  sourceContext = false
): Promise<void> {
  if (!isCurrent()) return;
  const queries = client.getQueryCache().findAll({
    queryKey: prMergeabilityQueryKey(id).slice(0, 1),
    predicate: ({ queryKey }) =>
      queryKey[1] === 'mergeability' ||
      queryKey[1] === 'merge-options' ||
      (sourceContext && queryKey[1] === 'source-context'),
  });
  const anchor = queries.find(
    ({ queryKey }) =>
      queryKey[2] === id &&
      typeof queryKey[3] === 'string' &&
      typeof queryKey[4] === 'string'
  );
  const repository =
    githubKey?.split('/pull/')[0].toLowerCase() ??
    (anchor
      ? `${anchor.queryKey[3]}/${anchor.queryKey[4]}`.toLowerCase()
      : undefined);
  const ids = new Set([id]);
  for (const { queryKey } of queries) {
    if (
      repository &&
      typeof queryKey[2] === 'string' &&
      `${queryKey[3]}/${queryKey[4]}`.toLowerCase() === repository
    ) {
      ids.add(queryKey[2]);
    }
  }
  await Promise.all(
    [...ids].flatMap((memberId) => [
      invalidateActivePrQuery(
        client,
        prMergeabilityQueryKey(memberId),
        isCurrent
      ),
      invalidateActivePrQuery(
        client,
        prMergeOptionsQueryKey(memberId),
        isCurrent
      ),
      ...(sourceContext
        ? [
            invalidateActivePrQuery(
              client,
              prSourceContextQueryKey(memberId),
              isCurrent
            ),
          ]
        : []),
    ])
  );
}

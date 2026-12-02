import { queryClient } from '@queries/client';
import { pullRequestMentionKeys } from '@queries/storage/keys';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { hashKey } from '@tanstack/solid-query';
import { createSignal, getListener, onCleanup } from 'solid-js';

function cachedPullRequest(id: string): ForeignEntity | null | undefined {
  const queryKey = pullRequestMentionKeys.foreignEntity(id).queryKey;
  const read = () => queryClient.getQueryData<ForeignEntity | null>(queryKey);
  // Snapshot callers do not need a subscription. A keyed row computation owns
  // its bridge, which Solid releases before reprojecting or removing the row.
  if (!getListener()) return read();
  // Keep this passive: even a disabled QueryObserver pins the shared query,
  // changes inactive refetch eligibility, and misses removal/recreation. Only
  // the matching hash reads data; unrelated cache events stop at the comparison.
  const queryHash = hashKey(queryKey);
  const [cached, setCached] = createSignal(read());
  const unsubscribe = queryClient.getQueryCache().subscribe((event) => {
    if (event.query.queryHash === queryHash) setCached(read());
  });
  onCleanup(unsubscribe);
  return cached();
}

/** A page read that started before the push cannot replace its newer metadata. */
export function applyCachedPullRequestUpdate(
  record: Extract<GraphqlSoupItem, { __typename: 'GraphqlSoupForeignEntity' }>
): Extract<GraphqlSoupItem, { __typename: 'GraphqlSoupForeignEntity' }> {
  if (record.foreignEntitySource !== 'github_pull_request') {
    return record;
  }
  const cached = cachedPullRequest(record.id);
  if (
    cached?.foreignEntitySource === 'github_pull_request' &&
    Date.parse(cached.updatedAt) >= Date.parse(record.updatedAt)
  ) {
    // Both feeds carry saved metadata. Replace it so a sparse snapshot after
    // reopening cannot resurrect closing fields from the previous page.
    return {
      ...record,
      sourceMetadata: cached.metadata,
      updatedAt: cached.updatedAt,
    };
  }
  return record;
}

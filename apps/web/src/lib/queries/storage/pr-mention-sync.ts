import { prMergeabilityQueryKey } from '@app/features/block-pr/data/keys';
import { changesKeys } from '@app/features/changes/queries/keys';
import { fireAndForget } from '@core/util/fireAndForget';
import { recordExternalWrite } from '@graphql-cache/exchange/external-writes';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { queryClient } from '@queries/client';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { getForeignEntityResponse } from '@service-storage/generated/zod';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import { z } from 'zod';
import { pullRequestMentionKeys, reviewsMergeabilityKeys } from './keys';
import { invalidateActivePrQuery } from './pr-detail-sync';

const pullRequestUpdatedSchema = getForeignEntityResponse.extend({
  metadata: z.record(z.string(), z.unknown()),
});

function newestRecordSnapshot(
  incoming: ForeignEntity,
  cached: readonly (ForeignEntity | null | undefined)[]
): ForeignEntity {
  let newest = incoming;
  for (const snapshot of cached) {
    if (
      snapshot?.id === incoming.id &&
      Date.parse(snapshot.updatedAt) > Date.parse(newest.updatedAt)
    ) {
      newest = snapshot;
    }
  }
  return newest;
}

export async function handlePullRequestUpdated(
  payload: unknown
): Promise<void> {
  const parsed = pullRequestUpdatedSchema.safeParse(payload);
  if (
    !parsed.success ||
    parsed.data.foreignEntitySource !== 'github_pull_request'
  ) {
    return;
  }
  const entity = parsed.data;
  const account = currentQueryAccount();
  if (!account) return;
  // Soup owns PR metadata. Fence old pages before updating mention and live queries.
  const host = getGraphqlSoupCacheHost();
  if (host) recordExternalWrite(host, ['GraphqlSoupForeignEntity']);
  const keys = [
    pullRequestMentionKeys.foreignEntity(entity.id).queryKey,
    pullRequestMentionKeys.byGithubKey(entity.foreignEntityId).queryKey,
  ];
  const cached = keys.map((queryKey) =>
    queryClient.getQueryData<ForeignEntity | null>(queryKey)
  );
  // A newer copy cannot suppress this record; reuse only same-record snapshots.
  let snapshot = newestRecordSnapshot(entity, cached);
  if (
    Date.parse(snapshot.updatedAt) > Date.parse(entity.updatedAt) &&
    cached.every(
      (current) =>
        current &&
        Date.parse(current.updatedAt) >= Date.parse(snapshot.updatedAt)
    )
  ) {
    return;
  }

  const githubKey = entity.foreignEntityId.toLowerCase();
  const liveQueries = queryClient.getQueryCache().findAll({
    queryKey: prMergeabilityQueryKey(entity.id).slice(0, 1),
    predicate: ({ queryKey }) => {
      if (queryKey[1] !== 'mergeability' && queryKey[1] !== 'merge-options')
        return false;
      if (queryKey[2] === entity.id) return true;
      const [, , , owner, repo, number] = queryKey;
      return (
        typeof owner === 'string' &&
        typeof repo === 'string' &&
        `${owner}/${repo}/pull/${number}`.toLowerCase() === githubKey
      );
    },
  });
  const mergeabilityKey = githubKey.replace('/pull/', '#');
  const mergeabilityQueries = queryClient.getQueryCache().findAll({
    queryKey: reviewsMergeabilityKeys.mergeability._def,
    predicate: (query) => {
      const requests = query.queryKey[2];
      return Array.isArray(requests) && requests.includes(mergeabilityKey);
    },
  });

  // Preserve lookups for newer snapshots that this push will not replace.
  // Live GitHub and statistics reads cancel and refresh independently below.
  await Promise.all(
    keys
      .filter((_, index) => {
        const current = cached[index];
        return (
          !current ||
          Date.parse(current.updatedAt) <= Date.parse(snapshot.updatedAt)
        );
      })
      .map((queryKey) => queryClient.cancelQueries({ queryKey, exact: true }))
  );
  if (!isCurrentQueryAccount(account)) return;
  snapshot = newestRecordSnapshot(
    snapshot,
    keys.map((queryKey) =>
      queryClient.getQueryData<ForeignEntity | null>(queryKey)
    )
  );
  let published = false;
  for (const queryKey of keys) {
    queryClient.setQueryData<ForeignEntity | null>(queryKey, (current) => {
      if (
        current === snapshot ||
        (current &&
          Date.parse(current.updatedAt) > Date.parse(snapshot.updatedAt))
      ) {
        return current;
      }
      published = true;
      return snapshot;
    });
  }
  if (!published) return;
  await Promise.all([
    ...liveQueries.map((query) =>
      invalidateActivePrQuery(queryClient, query.queryKey, () =>
        isCurrentQueryAccount(account)
      )
    ),
    ...mergeabilityQueries.map((query) =>
      invalidateActivePrQuery(queryClient, query.queryKey, () =>
        isCurrentQueryAccount(account)
      )
    ),
    // A push refreshes every mounted capture of this PR, not other PRs.
    invalidateActivePrQuery(
      queryClient,
      changesKeys.pullRequestStats(githubKey, '').queryKey.slice(0, -1),
      () => isCurrentQueryAccount(account)
    ),
  ]);
}

export function invalidatePullRequestMentions(): void {
  queryClient.invalidateQueries({ queryKey: pullRequestMentionKeys._def });
  fireAndForget(
    invalidateActivePrQuery(queryClient, changesKeys.pullRequestStats._def),
    'pr-stats-reconnect'
  );
}

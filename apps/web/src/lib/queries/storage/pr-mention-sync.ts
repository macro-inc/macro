import { changesKeys } from '@app/features/changes/queries/keys';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { queryClient } from '@queries/client';
import { notifyPullRequestSoupUpdated } from '@queries/soup/graphql/pr-update';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { getForeignEntityResponse } from '@service-storage/generated/zod';
import { z } from 'zod';
import { pullRequestMentionKeys, reviewsMergeabilityKeys } from './keys';
import {
  invalidateActivePrDetail,
  invalidateActivePrQuery,
} from './pr-detail-sync';

const pullRequestUpdatedSchema = getForeignEntityResponse.extend({
  metadata: z.record(z.string(), z.unknown()),
});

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
  const keys = [
    pullRequestMentionKeys.foreignEntity(entity.id).queryKey,
    pullRequestMentionKeys.byGithubKey(entity.foreignEntityId).queryKey,
  ];
  const current = queryClient.getQueryData<ForeignEntity | null>(keys[1]);
  if (current && Date.parse(current.updatedAt) > Date.parse(entity.updatedAt)) {
    return;
  }

  const githubKey = entity.foreignEntityId.toLowerCase();
  const mergeabilityKey = githubKey.replace('/pull/', '#');
  const mergeabilityQueries = queryClient.getQueryCache().findAll({
    queryKey: reviewsMergeabilityKeys.mergeability._def,
    predicate: (query) => {
      const requests = query.queryKey[2];
      return Array.isArray(requests) && requests.includes(mergeabilityKey);
    },
  });

  // Cancel only raw record lookups before publishing the saved snapshot.
  // Typed detail, checks, and stats reads drain independently below.
  await Promise.all(
    keys.map((queryKey) => queryClient.cancelQueries({ queryKey, exact: true }))
  );
  if (!isCurrentQueryAccount(account)) return;
  for (const queryKey of keys) {
    queryClient.setQueryData<ForeignEntity | null>(queryKey, (current) =>
      current && Date.parse(current.updatedAt) > Date.parse(entity.updatedAt)
        ? current
        : entity
    );
  }
  notifyPullRequestSoupUpdated();
  await Promise.all([
    invalidateActivePrDetail(queryClient, entity.id, entity.foreignEntityId),
    ...mergeabilityQueries.map((query) =>
      invalidateActivePrQuery(queryClient, query.queryKey)
    ),
    // A push refreshes every mounted capture of this PR, not other PRs.
    invalidateActivePrQuery(
      queryClient,
      changesKeys.pullRequestStats(githubKey, '').queryKey.slice(0, -1)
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

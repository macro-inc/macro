import { ThrownResultError, throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { pullRequestMentionKeys } from './keys';

const PR_MENTION_STALE_TIME = 60 * 1000;

type EnabledInput = boolean | Accessor<boolean>;

function readEnabled(enabled: EnabledInput | undefined): boolean {
  if (enabled === undefined) return true;
  return typeof enabled === 'function' ? enabled() : enabled;
}

function prMentionQueryOptions(id: string) {
  return {
    queryKey: pullRequestMentionKeys.foreignEntity(id).queryKey,
    queryFn: async (): Promise<ForeignEntity> =>
      await throwOnErr(() => storageServiceClient.getForeignEntity({ id })),
    staleTime: PR_MENTION_STALE_TIME,
    retry: 1,
  };
}

/**
 * Source name the GitHub webhook sync stores pull request mappings under.
 */
const GITHUB_PULL_REQUEST_SOURCE = 'github_pull_request';

/**
 * Resolve a pull request mention from its GitHub key (`owner/repo/pull/12`).
 *
 * A pull request that was just opened may not have been synced by the webhook
 * yet, so a `404` resolves to `null` data instead of an error and callers
 * receive the mapping through connection gateway when it appears.
 */
function pullRequestByGithubKeyQueryOptions(githubKey: string) {
  return {
    queryKey: pullRequestMentionKeys.byGithubKey(githubKey).queryKey,
    queryFn: async (): Promise<ForeignEntity | null> => {
      const result = await storageServiceClient.getForeignEntityBySource({
        source: GITHUB_PULL_REQUEST_SOURCE,
        foreignEntityId: githubKey,
      });

      if (result.isErr()) {
        if (result.error.some((error) => error.code === 'NOT_FOUND')) {
          return null;
        }

        throw new ThrownResultError(result.error);
      }

      return result.value;
    },
    staleTime: PR_MENTION_STALE_TIME,
    retry: 1,
  };
}

/** The cached pull request for a GitHub key, if a lookup already resolved it. */
export function getCachedPullRequestByGithubKey(
  githubKey: string
): ForeignEntity | undefined {
  return (
    queryClient.getQueryData<ForeignEntity | null>(
      pullRequestMentionKeys.byGithubKey(githubKey).queryKey
    ) ?? undefined
  );
}

/**
 * Resolve a pull request by GitHub key outside a component. The result shares
 * the `byGithubKey` cache and seeds the mention query, so a chip created from
 * it renders without a second request. Resolves `null` when the pull request
 * has not been synced or the lookup fails.
 */
export async function fetchPullRequestByGithubKey(
  githubKey: string
): Promise<ForeignEntity | null> {
  try {
    const entity = await queryClient.fetchQuery(
      pullRequestByGithubKeyQueryOptions(githubKey)
    );
    if (entity) {
      queryClient.setQueryData(
        pullRequestMentionKeys.foreignEntity(entity.id).queryKey,
        entity
      );
    }
    return entity;
  } catch {
    return null;
  }
}

export function usePullRequestByGithubKeyQuery(
  githubKey: Accessor<string | undefined>,
  enabled?: EnabledInput
) {
  return useQuery(() => {
    const key = githubKey();

    return {
      ...pullRequestByGithubKeyQueryOptions(key ?? ''),
      enabled: !!key && readEnabled(enabled),
    };
  });
}

export function usePrMentionQuery(
  id: Accessor<string>,
  enabled?: EnabledInput
) {
  return useQuery(() => ({
    ...prMentionQueryOptions(id()),
    enabled: !!id() && readEnabled(enabled),
  }));
}

/**
 * Resolve a pull request by Macro id outside a component, sharing the mention
 * query's cache. Resolves `null` when this viewer cannot read it or the
 * lookup fails.
 */
export async function fetchPullRequestById(
  id: string
): Promise<ForeignEntity | null> {
  try {
    return await queryClient.fetchQuery(prMentionQueryOptions(id));
  } catch {
    return null;
  }
}

function cachedPullRequestKey(target: {
  id?: string;
  githubKey?: string;
}): readonly unknown[] | undefined {
  if (target.id)
    return pullRequestMentionKeys.foreignEntity(target.id).queryKey;
  if (target.githubKey) {
    return pullRequestMentionKeys.byGithubKey(target.githubKey).queryKey;
  }
  return undefined;
}

/**
 * What the cache already knows about a pull request, without a request: the
 * record when a lookup found it, `null` when one settled without it (not
 * synced, or not readable by this viewer, including while a failed lookup
 * retries), `undefined` when none has settled. The Macro id wins over the
 * GitHub key when both are given.
 */
export function readCachedPullRequest(target: {
  id?: string;
  githubKey?: string;
}): ForeignEntity | null | undefined {
  const queryKey = cachedPullRequestKey(target);
  if (!queryKey) return undefined;
  const state = queryClient.getQueryState<ForeignEntity | null>(queryKey);
  if (!state) return undefined;
  // A failed refetch keeps the record it had confirmed.
  if (state.data) return state.data;
  if (state.status !== 'pending') return null;
  // A failed lookup that is being retried has still settled as a miss.
  return state.errorUpdatedAt > 0 ? null : undefined;
}

/**
 * Whether a lookup for this pull request is worth starting: none is in
 * flight and the last one settled longer ago than the mention's stale time,
 * so repeated hovers over a miss don't refetch it.
 */
export function pullRequestLookupIsDue(target: {
  id?: string;
  githubKey?: string;
}): boolean {
  const queryKey = cachedPullRequestKey(target);
  if (!queryKey) return false;
  const state = queryClient.getQueryState(queryKey);
  if (!state) return true;
  if (state.fetchStatus === 'fetching') return false;
  const settledAt = Math.max(state.dataUpdatedAt, state.errorUpdatedAt);
  return Date.now() - settledAt >= PR_MENTION_STALE_TIME;
}

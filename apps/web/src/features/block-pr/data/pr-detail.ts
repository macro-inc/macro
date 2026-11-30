import { usePending } from '@app/observability/flow';
import { queryReadyGate } from '@queries/gate';
import { useRefreshGithubPullRequest } from '@queries/storage/github-pull-requests';
import { githubPullRequestChangesKeys } from '@queries/storage/keys';
import { type Accessor, createEffect, on } from 'solid-js';
import {
  prMergeOptionsQueryKey,
  usePrMergeOptionsQuery,
} from './merge-options';
import { prMergeabilityQueryKey, usePrMergeabilityQuery } from './mergeability';
import { createPrDiscussionSource } from './prDiscussionSource';
import {
  type PrForeignEntityData,
  prForeignEntityQueryKey,
  usePrForeignEntityQuery,
} from './queries';

/** Shared data model for routed, split, and embedded PR page hosts. */
export function usePrDetail(
  foreignEntityId: Accessor<string>,
  options: { mergeOptions?: Accessor<boolean> } = {}
) {
  const query = usePrForeignEntityQuery(foreignEntityId);
  usePending('pr.detail', () => query.isLoading);
  const discussionSource = createPrDiscussionSource();
  const data = (): PrForeignEntityData | undefined =>
    query.isPending ? undefined : query.data;
  const openReference = () => {
    const detail = data();
    return detail?.pullRequest.status === 'open' ? detail.prRef : undefined;
  };
  const mergeabilityQuery = usePrMergeabilityQuery(
    foreignEntityId,
    openReference
  );
  createEffect(
    on(
      () => Boolean(openReference()),
      (enabled) => {
        if (enabled)
          usePending('pr.mergeability', () => mergeabilityQuery.isLoading);
      }
    )
  );
  const mergeability = () =>
    mergeabilityQuery.isPending ? undefined : mergeabilityQuery.data?.state;
  const mergeOptionsReference = () =>
    options.mergeOptions?.() ? data()?.prRef : undefined;
  const mergeOptionsQuery = usePrMergeOptionsQuery(
    foreignEntityId,
    mergeOptionsReference
  );
  createEffect(
    on(
      () => Boolean(mergeOptionsReference()),
      (enabled) => {
        if (enabled)
          usePending('pr.merge_options', () => mergeOptionsQuery.isLoading);
      }
    )
  );
  const mergeOptions = () =>
    queryReadyGate(mergeOptionsQuery) ? mergeOptionsQuery.data : undefined;
  const changeCounts = () => {
    const pullRequest = data()?.pullRequest;
    return pullRequest?.additions != null && pullRequest.deletions != null
      ? { additions: pullRequest.additions, deletions: pullRequest.deletions }
      : undefined;
  };
  useRefreshGithubPullRequest(
    () => {
      const pullRequest = data()?.pullRequest;
      if (!pullRequest) return undefined;
      return {
        displayName: pullRequest.displayName,
        githubKey: pullRequest.githubKey,
        number: pullRequest.number,
        owner: pullRequest.owner,
        repo: pullRequest.repo,
        url: pullRequest.url,
      };
    },
    () => {
      const id = foreignEntityId();
      return [
        prForeignEntityQueryKey(id),
        prMergeabilityQueryKey(id),
        prMergeOptionsQueryKey(id),
        githubPullRequestChangesKeys.summary(id).queryKey,
      ];
    }
  );
  return {
    query,
    data,
    discussionSource,
    changeCounts,
    mergeability,
    mergeOptions,
  };
}

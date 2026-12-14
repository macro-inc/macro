import { usePending } from '@app/observability/flow';
import { queryReadyGate } from '@queries/gate';
import { usePrSourceContextQuery } from '@queries/storage/pr-source-context';
import { type Accessor, createEffect, on } from 'solid-js';
import { usePrMergeOptionsQuery } from './merge-options';
import { usePrMergeabilityQuery } from './mergeability';
import { createPrDiscussionSource } from './prDiscussionSource';
import { type PrForeignEntityData, usePrForeignEntityQuery } from './queries';

/** Shared data model for routed, split, and embedded PR page hosts. */
export function usePrDetail(
  foreignEntityId: Accessor<string>,
  options: {
    mergeOptions?: Accessor<boolean>;
    sourceContext?: Accessor<boolean>;
  } = {}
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
  // Identity links use the record ID directly; stored stack data arrives in Soup.
  const sourceContextQuery = usePrSourceContextQuery(
    foreignEntityId,
    () => options.sourceContext?.() ?? false
  );
  const sourceContext = () =>
    queryReadyGate(sourceContextQuery) ? sourceContextQuery.data : undefined;
  // The source record names the PR long before Soup's by-ID read answers, so
  // merge options start from whichever identity arrives first.
  const mergeOptionsReference = () =>
    options.mergeOptions?.()
      ? (data()?.prRef ?? sourceContext()?.prRef)
      : undefined;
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
  return {
    query,
    data,
    discussionSource,
    changeCounts,
    mergeability,
    mergeOptions,
    sourceContext,
    sourceContextError: () => sourceContextQuery.error,
    retrySourceContext: async () => {
      if (!options.sourceContext?.() || !foreignEntityId()) return;
      await sourceContextQuery.refetch();
    },
  };
}

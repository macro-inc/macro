/**
 * The routines an artifact's pages may ask to run now, for its Access tab:
 * the list, the owner's preview, approval and revocation, over the document
 * storage service's `/artifacts/{id}/refresh` routes. A page's own requests
 * go through the frame's bridge, not here.
 */

import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { RefreshesResponse } from '@service-storage/generated/schemas/refreshesResponse';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

/** Every refresh the artifact declares or serves, as the Access tab loads them. */
export function refreshesQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.refreshes(documentId).queryKey,
    queryFn: async () =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.refreshes(documentId)
      ),
  });
}

/**
 * Every refresh the artifact declares or serves, with who approves them.
 * `enabled` off skips it, for a card that does not yet know it shows an
 * artifact.
 */
export function useRefreshes(
  documentId: Accessor<string>,
  enabled: Accessor<boolean> = () => true
) {
  return useQuery(
    () => ({ ...refreshesQueryOptions(documentId()), enabled: enabled() }),
    () => queryClient
  );
}

/** When the artifact's data was last refreshed: its routines' latest run. */
export function lastRefreshedAt(
  overview: RefreshesResponse | undefined
): string | undefined {
  const runs = (overview?.refreshes ?? []).flatMap((refresh) =>
    refresh.lastRunAt ? [refresh.lastRunAt] : []
  );
  return runs.reduce<string | undefined>(
    (latest, run) =>
      !latest || new Date(run) > new Date(latest) ? run : latest,
    undefined
  );
}

/** The routines an artifact's pages may run, declared or approved. */
export function refreshRoutineIds(
  overview: RefreshesResponse | undefined
): string[] {
  const ids = (overview?.refreshes ?? []).flatMap((refresh) =>
    [refresh.approved?.routineId, refresh.declared?.routineId].filter(
      (id): id is string => !!id
    )
  );
  return [...new Set(ids)];
}

/**
 * How many refreshes wait for the owner: never approved, changed in the
 * page, or the routine changed since.
 */
export function waitingRefreshCount(overview: RefreshesResponse | undefined) {
  if (!overview?.callerIsOwner) return 0;
  return overview.refreshes.filter(
    (refresh) =>
      refresh.status === 'waiting' ||
      refresh.status === 'changed' ||
      refresh.status === 'routine_changed'
  ).length;
}

function previewQueryOptions(documentId: string, name: string) {
  return queryOptions({
    queryKey: artifactKeys.refreshPreview(documentId, name).queryKey,
    queryFn: async () =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.previewRefresh(documentId, name)
      ),
    retry: false,
  });
}

/** What approving `name` would let pages run. */
export function useRefreshPreview(
  documentId: Accessor<string>,
  name: Accessor<string>
) {
  return useQuery(
    () => previewQueryOptions(documentId(), name()),
    () => queryClient
  );
}

function invalidate(documentId: string) {
  return queryClient.invalidateQueries({
    queryKey: artifactKeys.refreshes(documentId).queryKey,
  });
}

function approveOptions(documentId: string) {
  return {
    mutationFn: async (args: {
      name: string;
      routineId: string;
      gapSeconds: number;
    }) =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.approveRefresh(documentId, args.name, {
          routineId: args.routineId,
          gapSeconds: args.gapSeconds,
        })
      ),
    onSettled: () => invalidate(documentId),
  };
}

function revokeOptions(documentId: string) {
  return {
    mutationFn: async (name: string) =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.revokeRefresh(documentId, name)
      ),
    onSettled: () => invalidate(documentId),
  };
}

/** Approve or revoke one of the artifact's refreshes. */
export function useRefreshActions(documentId: Accessor<string>) {
  const approve = useMutation(
    () => approveOptions(documentId()),
    () => queryClient
  );
  const revoke = useMutation(
    () => revokeOptions(documentId()),
    () => queryClient
  );
  return { approve, revoke };
}

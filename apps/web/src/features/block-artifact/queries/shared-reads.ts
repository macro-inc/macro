/**
 * An artifact's shared reads for its Access tab, the owner's preview,
 * approval, revocation and refresh, and the artifacts sharing a database,
 * over the document storage service's `/artifacts` routes.
 */

import { ThrownResultError, throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { SHARED_READ_TOO_LARGE } from '@service-storage/artifacts';
import { storageServiceClient } from '@service-storage/client';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

/** Every read the artifact declares or shares, as the Access tab loads them. */
export function sharedReadsQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.sharedReads(documentId).queryKey,
    queryFn: async () =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.sharedReads(documentId)
      ),
  });
}

/** Every read the artifact declares or shares, with who approves them. */
export function useSharedReads(documentId: Accessor<string>) {
  return useQuery(
    () => sharedReadsQueryOptions(documentId()),
    () => queryClient
  );
}

/** How many reads wait for the owner: never approved, or changed since. */
export function waitingCount(overview: SharedReadsResponse | undefined) {
  if (!overview?.callerIsOwner) return 0;
  return overview.reads.filter(
    (read) => read.status === 'waiting' || read.status === 'changed'
  ).length;
}

/** Whether a shared read failed because its answer is too large to share. */
export function isSharedReadTooLarge(error: unknown): boolean {
  return (
    error instanceof ThrownResultError &&
    error.errors.some((e) => e.message === SHARED_READ_TOO_LARGE)
  );
}

/** Whether a read shares data now, so only the owner passes the artifact on. */
export function sharesData(overview: SharedReadsResponse | undefined) {
  return overview?.reads.some((read) => read.grantedQueryId != null) ?? false;
}

function previewQueryOptions(documentId: string, name: string) {
  return queryOptions({
    queryKey: artifactKeys.sharedReadPreview(documentId, name).queryKey,
    queryFn: async () =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.previewSharedRead(documentId, name)
      ),
    // The preview runs the query; never refetch it behind the dialog.
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
}

/** What approving `name` would share, run with the owner's access. */
export function useSharedReadPreview(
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
    queryKey: artifactKeys.sharedReads(documentId).queryKey,
  });
}

/**
 * The reads a public link holds at the rows they have: approved as the page
 * declares them, kept up to date, and not chosen to stay current on a public
 * link. A changed read waits for review, so it is left alone.
 */
export function readsHeldOnPublicLink(
  reads: readonly SharedReadResponse[]
): Array<{ name: string; savedQueryId: string }> {
  return reads.flatMap((read) =>
    read.status === 'approved' &&
    read.grantedQueryId &&
    !read.frozen &&
    !read.currentOnPublicLink
      ? [{ name: read.name, savedQueryId: read.grantedQueryId }]
      : []
  );
}

/**
 * Keep `reads` up to date on the public link too: each is approved again,
 * kept up to date and current on a public link, which re-runs it now.
 * Returns how many failed.
 */
export async function keepSharedReadsCurrent(
  documentId: string,
  reads: ReadonlyArray<{ name: string; savedQueryId: string }>
): Promise<number> {
  const results = await Promise.allSettled(
    reads.map((read) =>
      throwOnErr(() =>
        storageServiceClient.artifacts.approveSharedRead(
          documentId,
          read.name,
          {
            savedQueryId: read.savedQueryId,
            frozen: false,
            currentOnPublicLink: true,
          }
        )
      )
    )
  );
  await invalidate(documentId);
  return results.filter((result) => result.status === 'rejected').length;
}

/** Approve, revoke or refresh one of the artifact's reads. */
export function useSharedReadActions(documentId: Accessor<string>) {
  const approve = useMutation(
    () => ({
      mutationFn: async (args: {
        name: string;
        savedQueryId: string;
        frozen: boolean;
        /** Keep it up to date while the artifact's public page serves. */
        currentOnPublicLink?: boolean;
      }) =>
        await throwOnErr(() =>
          storageServiceClient.artifacts.approveSharedRead(
            documentId(),
            args.name,
            {
              savedQueryId: args.savedQueryId,
              frozen: args.frozen,
              currentOnPublicLink: args.currentOnPublicLink ?? false,
            }
          )
        ),
      onSettled: () => invalidate(documentId()),
    }),
    () => queryClient
  );
  const revoke = useMutation(
    () => ({
      mutationFn: async (name: string) =>
        await throwOnErr(() =>
          storageServiceClient.artifacts.revokeSharedRead(documentId(), name)
        ),
      onSettled: () => invalidate(documentId()),
    }),
    () => queryClient
  );
  const refresh = useMutation(
    () => ({
      mutationFn: async (name: string) =>
        await throwOnErr(() =>
          storageServiceClient.artifacts.refreshSharedRead(documentId(), name)
        ),
      onSettled: () => invalidate(documentId()),
    }),
    () => queryClient
  );
  return { approve, revoke, refresh };
}

function exposingQueryOptions(databaseId: string) {
  return queryOptions({
    queryKey: artifactKeys.exposing(databaseId).queryKey,
    queryFn: async () =>
      (
        await throwOnErr(() =>
          storageServiceClient.artifacts.exposingDatabase(databaseId)
        )
      ).artifacts,
  });
}

/** The artifacts sharing reads of a database, for its share dialog. */
export function useArtifactsExposingDatabase(databaseId: Accessor<string>) {
  return useQuery(
    () => exposingQueryOptions(databaseId()),
    () => queryClient
  );
}

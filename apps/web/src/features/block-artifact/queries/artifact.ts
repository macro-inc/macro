/**
 * An artifact's served version and history, a content token for the frame,
 * and restoring an old version, over the document storage service's
 * `/artifacts` routes.
 */

import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { ArtifactViewResponse } from '@service-storage/generated/schemas/artifactViewResponse';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

/**
 * Whether a refused view means only the artifact's link lets the person in,
 * so they belong on its public page.
 */
export { isLinkOnly } from '@service-storage/artifacts';

function artifactQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.artifact(documentId).queryKey,
    queryFn: async () =>
      await throwOnErr(() => storageServiceClient.artifacts.get(documentId)),
  });
}

function versionsQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.versions(documentId).queryKey,
    queryFn: async () =>
      (
        await throwOnErr(() =>
          storageServiceClient.artifacts.versions(documentId)
        )
      ).versions,
  });
}

/**
 * The artifact and the version it serves. `enabled` off skips it: a visitor
 * on a public link can't read it, and gets what they need from the public
 * view instead.
 */
export function useArtifact(
  documentId: Accessor<string>,
  enabled: Accessor<boolean> = () => true
) {
  return useQuery(
    () => ({ ...artifactQueryOptions(documentId()), enabled: enabled() }),
    () => queryClient
  );
}

/** The artifact and the version it serves, from the cache when it has it. */
export async function fetchArtifact(documentId: string) {
  return await queryClient.fetchQuery(artifactQueryOptions(documentId));
}

/** The artifact's versions, newest first. */
export function useArtifactVersions(documentId: Accessor<string>) {
  return useQuery(
    () => versionsQueryOptions(documentId()),
    () => queryClient
  );
}

/**
 * A frame URL and a content token for one viewer and version. Never cached:
 * each token lasts minutes and names the viewer.
 */
export async function fetchArtifactView(
  documentId: string,
  version: number | undefined,
  scene: string | undefined
): Promise<ArtifactViewResponse> {
  return await throwOnErr(() =>
    storageServiceClient.artifacts.view(documentId, { version, scene })
  );
}

function restoreOptions(documentId: string) {
  return {
    mutationFn: async (args: { version: number; baseVersion: number }) =>
      await throwOnErr(() =>
        storageServiceClient.artifacts.restore(documentId, args.version, {
          baseVersion: args.baseVersion,
        })
      ),
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({
          queryKey: artifactKeys.artifact(documentId).queryKey,
        }),
        queryClient.invalidateQueries({
          queryKey: artifactKeys.versions(documentId).queryKey,
        }),
      ]),
  };
}

/** Save an old version again as the newest. */
export function useRestoreArtifactVersion(documentId: Accessor<string>) {
  return useMutation(
    () => restoreOptions(documentId()),
    () => queryClient
  );
}

/**
 * The team gallery and remixing: the artifacts a team's members listed for
 * it, whether one is listed, listing it (its owner's choice, which shares it
 * with the team at Can view), and remixing one into a new artifact the
 * caller owns.
 */

import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import type { ArtifactGalleryEntry } from '@service-storage/artifacts';
import { storageServiceClient } from '@service-storage/client';
import type { ArtifactResponse } from '@service-storage/generated/schemas/artifactResponse';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

function galleryQueryOptions() {
  return queryOptions({
    queryKey: artifactKeys.gallery.queryKey,
    queryFn: async (): Promise<ArtifactGalleryEntry[]> =>
      (await throwOnErr(() => storageServiceClient.artifacts.gallery()))
        .artifacts,
    staleTime: 60_000,
  });
}

function galleryListingQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.galleryListing(documentId).queryKey,
    queryFn: async (): Promise<boolean> =>
      (
        await throwOnErr(() =>
          storageServiceClient.artifacts.galleryListing(documentId)
        )
      ).listed,
  });
}

/** The caller's team's gallery; nothing is asked while `enabled` is false. */
export function useArtifactGallery(enabled: Accessor<boolean>) {
  return useQuery(
    () => ({ ...galleryQueryOptions(), enabled: enabled() }),
    () => queryClient
  );
}

/**
 * Whether the artifact is listed in its team's gallery. Only its owner can
 * ask, so `enabled` is whether the viewer owns it.
 */
export function useGalleryListing(
  documentId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(
    () => ({
      ...galleryListingQueryOptions(documentId()),
      enabled: enabled(),
    }),
    () => queryClient
  );
}

/** List or unlist an artifact, for its owner; the gallery reads again. */
export function useSetGalleryListing() {
  return useMutation(
    () => ({
      mutationFn: async (args: { documentId: string; listed: boolean }) =>
        (
          await throwOnErr(() =>
            storageServiceClient.artifacts.setGalleryListing(
              args.documentId,
              args.listed
            )
          )
        ).listed,
      onSuccess: (
        listed: boolean,
        args: { documentId: string; listed: boolean }
      ) => {
        queryClient.setQueryData(
          artifactKeys.galleryListing(args.documentId).queryKey,
          listed
        );
      },
      onError: () => {
        toast.failure(t('artifactAccess.galleryFailed'));
      },
      onSettled: () =>
        queryClient.invalidateQueries({
          queryKey: artifactKeys.gallery.queryKey,
        }),
    }),
    () => queryClient
  );
}

/**
 * Remix an artifact into a new one the caller owns. Resolves with the new
 * artifact, which the caller opens; a failure says so in a toast.
 */
export function useRemixArtifact() {
  return useMutation(
    () => ({
      mutationFn: async (documentId: string): Promise<ArtifactResponse> =>
        await throwOnErr(() =>
          storageServiceClient.artifacts.remix(documentId, { name: null })
        ),
      onSuccess: (remix: ArtifactResponse) => {
        queryClient.setQueryData(
          artifactKeys.artifact(remix.documentId).queryKey,
          remix
        );
        toast.success(t('artifacts.remixed', { name: remix.name }));
      },
      onError: () => {
        toast.failure(t('artifacts.remixFailed'));
      },
      onSettled: () =>
        queryClient.invalidateQueries({
          queryKey: artifactKeys.gallery.queryKey,
        }),
    }),
    () => queryClient
  );
}

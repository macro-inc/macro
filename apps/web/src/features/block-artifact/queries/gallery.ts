/**
 * The Artifacts page's reads and remixing: the artifacts the person can
 * open (the Soup listing, narrowed to `artifact` documents), the artifacts a
 * team's members listed in its gallery, whether one is listed, listing it
 * (its owner's choice, which shares it with the team at Can view), and
 * remixing one into a new artifact the caller owns.
 */

import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import type { DateValue } from '@core/util/date';
import { throwOnErr } from '@core/util/result';
import { isDocumentEntity } from '@entity';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  type SoupItemsQueryOptions,
  useSoupItemsQuery,
} from '@queries/soup/items';
import type { ArtifactGalleryEntry } from '@service-storage/artifacts';
import { storageServiceClient } from '@service-storage/client';
import type { ArtifactResponse } from '@service-storage/generated/schemas/artifactResponse';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import type { ArtifactDocument, GalleryListing } from '../core/gallery';
import { artifactKeys } from './keys';

/** Artifacts only, newest saved first; the page lists the 200 newest. */
const ARTIFACT_DOCUMENTS_INPUT: SoupInitialInput = soupInputFromQuery(
  defineQueryFilters({ include: { fileType: ['artifact'] } }),
  { limit: 200, sort: { method: 'UPDATED_AT' } }
).initial;

const ARTIFACT_DOCUMENTS_OPTIONS: SoupItemsQueryOptions = {
  ...QUICK_ACCESS_FEED_OPTIONS,
  staleTime: 60_000,
};

function isoDate(value: DateValue | null | undefined): string {
  if (!value) return new Date(0).toISOString();
  return new Date(value).toISOString();
}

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
  const query = useQuery(
    () => ({ ...galleryQueryOptions(), enabled: enabled() }),
    () => queryClient
  );
  const listings = createMemo<GalleryListing[] | undefined>(() => {
    if (!queryReadyGate(query)) return undefined;
    return query.data.map((entry) => ({
      documentId: entry.documentId,
      name: entry.name,
      ownerId: entry.ownerId,
      updatedAt: isoDate(entry.updatedAt),
      currentVersion: entry.currentVersion,
      remixCount: entry.remixCount,
    }));
  });
  return {
    listings,
    isPending: () => query.isPending,
    isError: () => query.isError,
    refetch: () => query.refetch(),
  };
}

/**
 * The artifacts the person can open: their own and the ones shared with
 * them, from the same Soup listing Drive reads, narrowed to `artifact`
 * documents. `documents` is undefined until the first page answers.
 */
export function useArtifactDocuments() {
  const query = useSoupItemsQuery(
    () => ARTIFACT_DOCUMENTS_INPUT,
    () => ARTIFACT_DOCUMENTS_OPTIONS
  );
  const documents = createMemo<ArtifactDocument[] | undefined>(() => {
    if (!queryReadyGate(query)) return undefined;
    return query.data.entities
      .filter(isDocumentEntity)
      .filter((document) => document.fileType === 'artifact')
      .map((document) => ({
        documentId: document.id,
        name: document.name,
        ownerId: document.ownerId,
        updatedAt: isoDate(document.updatedAt ?? document.createdAt),
      }));
  });
  return {
    documents,
    isPending: () => query.isPending,
    isError: () => query.error !== null,
    refetch: () => query.refetch(),
  };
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

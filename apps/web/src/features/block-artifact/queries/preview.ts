/**
 * The stored picture of an artifact's page that its card on the Artifacts
 * page shows (`GET /artifacts/{id}/preview`). The storage service renders it
 * after each save; until then, and for a person who may not see it, there is
 * none, and the card keeps its placeholder.
 */

import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

/** How long a fetched picture is shown before it is asked for again. */
const PREVIEW_STALE_MS = 5 * 60_000;

/** Answers that mean "no picture to show", not a failure. */
const NO_PREVIEW = new Set(['NOT_FOUND', 'FORBIDDEN']);

function artifactPreviewQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.preview(documentId).queryKey,
    // No picture yet, or none this person may see, is an answer (`null`),
    // so it is neither retried nor reported; anything else fails as usual.
    queryFn: async (): Promise<Blob | null> => {
      const result = await storageServiceClient.artifacts.preview(documentId);
      if (
        result.isErr() &&
        result.error.some((error) => NO_PREVIEW.has(error.code))
      ) {
        return null;
      }
      const bytes = await throwOnErr(() => Promise.resolve(result));
      return new Blob([bytes], { type: 'image/webp' });
    },
    staleTime: PREVIEW_STALE_MS,
  });
}

/**
 * The picture of an artifact's page, or `null` when it has none to show.
 * Nothing is asked while `enabled` is false; a picture already fetched stays.
 */
export function useArtifactPreview(
  documentId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(
    () => ({
      ...artifactPreviewQueryOptions(documentId()),
      enabled: enabled(),
    }),
    () => queryClient
  );
}

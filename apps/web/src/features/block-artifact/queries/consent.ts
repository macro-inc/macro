/**
 * The viewer's one-time consent to an artifact's page acting as them, for
 * the artifact's side panel: whether it is given, withdrawing it, and offering it again.
 */

import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { sessionFor } from '../primitives/create-artifact-runtime';
import { artifactKeys } from './keys';

function consentQueryOptions(documentId: string) {
  return queryOptions({
    queryKey: artifactKeys.consent(documentId).queryKey,
    queryFn: async () =>
      (
        await throwOnErr(() =>
          storageServiceClient.artifacts.consent(documentId)
        )
      ).consent ?? null,
  });
}

/** The viewer's consent on an artifact, with withdraw and allow. */
export function useViewerConsent(documentId: Accessor<string>) {
  const consent = useQuery(
    () => consentQueryOptions(documentId()),
    () => queryClient
  );
  const refresh = () =>
    queryClient.invalidateQueries({
      queryKey: artifactKeys.consent(documentId()).queryKey,
    });
  const withdraw = useMutation(
    () => ({
      mutationFn: async () => {
        await throwOnErr(() =>
          storageServiceClient.artifacts.revokeConsent(documentId())
        );
        // Open pages ask again before their next request as the viewer.
        sessionFor(documentId()).withdrawn();
      },
      onSettled: refresh,
    }),
    () => queryClient
  );
  return {
    /** Whether the consent has been read; until then neither state shows. */
    known: () => !consent.isPending,
    granted: () => !consent.isPending && consent.data != null,
    withdraw: async () => {
      await withdraw.mutateAsync();
    },
    /** Ask again, in the same dialog a page's first request opens. */
    allow: async () => {
      await sessionFor(documentId()).review();
      await refresh();
    },
  };
}

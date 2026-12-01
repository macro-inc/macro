/**
 * The artifacts a person pinned to the sidebar rail, kept on the server so
 * they follow the person across devices. The server lists only artifacts the
 * person can still open, so a pin whose access ended disappears.
 */

import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import type { ArtifactRailPin } from '@service-storage/artifacts';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

function pinsQueryOptions() {
  return queryOptions({
    queryKey: artifactKeys.pins.queryKey,
    queryFn: async (): Promise<ArtifactRailPin[]> =>
      (await throwOnErr(() => storageServiceClient.artifacts.pins())).pins,
    staleTime: 60_000,
  });
}

/** The person's rail pins; nothing is asked while `enabled` is false. */
export function useArtifactPins(enabled: Accessor<boolean>) {
  return useQuery(
    () => ({ ...pinsQueryOptions(), enabled: enabled() }),
    () => queryClient
  );
}

/** Pin or unpin an artifact, with a toast saying what happened. */
export function useToggleArtifactPin() {
  return useMutation(
    () => ({
      mutationFn: async (args: { documentId: string; pinned: boolean }) => {
        if (args.pinned) {
          await throwOnErr(() =>
            storageServiceClient.artifacts.unpin(args.documentId)
          );
        } else {
          await throwOnErr(() =>
            storageServiceClient.artifacts.pin(args.documentId)
          );
        }
        return !args.pinned;
      },
      onSuccess: (pinned: boolean) => {
        toast.success(pinned ? t('artifacts.pinned') : t('artifacts.unpinned'));
      },
      onError: (error: unknown) => {
        toast.failure(
          thrownResultErrorHasCode(error, 'CONFLICT')
            ? t('artifacts.railFull')
            : t('artifacts.pinFailed')
        );
      },
      onSettled: () =>
        queryClient.invalidateQueries({
          queryKey: artifactKeys.pins.queryKey,
        }),
    }),
    () => queryClient
  );
}

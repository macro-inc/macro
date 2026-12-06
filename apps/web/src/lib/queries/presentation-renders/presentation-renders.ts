import { throwOnErr } from '@core/util/result';
import {
  currentQueryAccount,
  queryAccountSession,
} from '@queries/auth/account-scope';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, skipToken, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { presentationRenderKeys } from './keys';

/** A stored slide render AI tools made from a deck, as a tool result names it. */
export interface PresentationRenderRef {
  documentId: string;
  fileId: string;
}

function presentationRenderOptions(render: PresentationRenderRef) {
  // Keyed by sign-in, so bytes one account read never reach another.
  const account = currentQueryAccount();
  return queryOptions({
    queryKey: presentationRenderKeys.image(
      queryAccountSession(),
      account?.userId,
      render.documentId,
      render.fileId
    ).queryKey,
    queryFn: account
      ? () =>
          throwOnErr(() => storageServiceClient.getPresentationRender(render))
      : skipToken,
    // A stored render never changes.
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
}

/** The PNG bytes of a slide render, read with the viewer's access to the deck. */
export function usePresentationRenderQuery(
  render: Accessor<PresentationRenderRef>
) {
  return useQuery(() => presentationRenderOptions(render()));
}

import { throwOnErr } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import { useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { presentationRenderKeys } from './keys';

/** A stored slide render AI tools made from a deck, as a tool result names it. */
export interface PresentationRenderRef {
  documentId: string;
  fileId: string;
}

function presentationRenderOptions(render: PresentationRenderRef) {
  return {
    queryKey: presentationRenderKeys.image(render.documentId, render.fileId)
      .queryKey,
    queryFn: () =>
      throwOnErr(() => storageServiceClient.getPresentationRender(render)),
    // A stored render never changes.
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  };
}

/** The PNG bytes of a slide render, read with the viewer's access to the deck. */
export function usePresentationRenderQuery(
  render: Accessor<PresentationRenderRef>
) {
  return useQuery(() => presentationRenderOptions(render()));
}

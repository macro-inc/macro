import { throwOnErr } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import { useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { documentBodyKeys } from './keys';

const STALE_TIME = 60 * 1000;

/**
 * A markdown document's or task's body as Markdown, for a read-only picture
 * of it where its editor isn't mounted (a card of the Notifications feed).
 * Reading it marks nothing read and records no open.
 */
export function documentMarkdownQueryOptions(documentId: string) {
  return {
    queryKey: documentBodyKeys.markdown(documentId).queryKey,
    queryFn: async () => {
      const body = await throwOnErr(() =>
        storageServiceClient.getDocumentMarkdown({ documentId })
      );
      return body.markdown;
    },
    staleTime: STALE_TIME,
    enabled: !!documentId,
  };
}

export function useDocumentMarkdownQuery(documentId: Accessor<string>) {
  return useQuery(() => documentMarkdownQueryOptions(documentId()));
}

/** Read a document's body again, as when what shows it learns it changed. */
export function refreshDocumentMarkdown(documentId: string) {
  queryClient.invalidateQueries({
    queryKey: documentBodyKeys.markdown(documentId).queryKey,
  });
}

import { createSearchParams } from '@app/lib/split-router';
import { type Accessor, createEffect, on } from 'solid-js';
import { URL_PARAMS } from '../constants';
import { markdownDetailSearch } from '../markdown-route';

type MarkdownRouteSearch = {
  documentId: string;
  nodeId: string;
  commentId: string;
};

/** The editor location a route request names for this document, if any. */
export function markdownRouteLocation(
  search: MarkdownRouteSearch,
  documentId: string
): Record<string, string> | undefined {
  if (search.documentId && search.documentId !== documentId) return;
  if (search.nodeId) return { [URL_PARAMS.nodeId]: search.nodeId };
  if (search.commentId) return { [URL_PARAMS.commentId]: search.commentId };
}

/** Deliver route requests to the editor's existing queued location handler. */
export function createMarkdownRouteNavigation(
  documentId: Accessor<string>,
  navigate: (params: Record<string, string>) => void
) {
  const [search] = createSearchParams(markdownDetailSearch);
  createEffect(
    on(
      () =>
        [
          search.nodeId,
          search.commentId,
          search.seek,
          search.documentId,
          documentId(),
        ] as const,
      () => {
        const location = markdownRouteLocation(search, documentId());
        if (location) navigate(location);
      }
    )
  );
}

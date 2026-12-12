import type { ThreadId } from '@core/comments/commentType';
import { createMemo, createSelector } from 'solid-js';
import { usePdfComments } from '../../context/pdf-comments-context';
import { usePdfDocument } from '../../context/pdf-document-context';
import { useCommentPlaceables, useFreeComments } from './freeComments';
import { useHighlightComments } from './highlightComments';

export const useIsActiveThreadSelector = () => {
  const isSelected = createSelector(
    usePdfComments().activeThreadId,
    (id: ThreadId | null, activeId) => {
      if (id == null) return false;
      return id === activeId;
    }
  );
  return isSelected;
};

export function usePdfCommentProjection() {
  const highlightComments = useHighlightComments();
  const freeComments = useFreeComments();
  return createMemo(() => [...highlightComments(), ...freeComments()]);
}

export const useHasComments = () => {
  const comments = usePdfComments().all;
  return () => comments().length > 0;
};

/**
 * Whether the PDF has a comment thread, saved or being written. It reads the
 * comment data, so it is known before the pages load and the threads are laid
 * out beside them.
 */
export function usePdfHasThreads() {
  const highlightsByPage = usePdfDocument().annotations.highlightsByPage;
  const commentPlaceables = useCommentPlaceables();
  return createMemo(() => {
    const hasFreeThread = commentPlaceables().some(
      (placeable) =>
        placeable.payload == null || placeable.payload.comments.length > 0
    );
    if (hasFreeThread) return true;
    return Object.values(highlightsByPage).some(
      (highlights) =>
        highlights != null &&
        Object.values(highlights).some(
          (highlight) =>
            highlight != null &&
            (highlight.hasTempThread ||
              (highlight.thread?.comments.length ?? 0) > 0)
        )
    );
  });
}

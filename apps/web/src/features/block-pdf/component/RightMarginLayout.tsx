import {
  GUTTER_MARGIN,
  MIN_RIGHT_COLUMN_WIDTH,
  THREAD_WIDTH,
} from '@block-pdf/signal/viewerThreeColumnLayout';
import { usePageCommentLayout } from '@block-pdf/store/comments/commentLayout';
import { usePdfThreadCommentsContext } from '@block-pdf/store/comments/threadContext';
import type { ThreadId } from '@core/comments/commentType';
import {
  baseCommentTheme,
  CommentsContext,
  Thread,
} from '@core/comments/Thread';
import { Key } from '@solid-primitives/keyed';
import { createSelector } from 'solid-js';
import { usePdfComments } from '../context/pdf-comments-context';

const rightMarginStyle = {
  minWidth: `${MIN_RIGHT_COLUMN_WIDTH}px`,
  width: `${THREAD_WIDTH - GUTTER_MARGIN * 2}px`,
  right: `${-THREAD_WIDTH + GUTTER_MARGIN}px`,
};

export function RightMarginLayout(props: { pageIndex: number }) {
  return (
    <div
      class="rightMargin absolute top-0 z-pdf-comments pointer-events-auto [transition: width 0.05s linear, right 0.05s linear]"
      style={rightMarginStyle}
    >
      <CommentsAndSuggestions pageIndex={props.pageIndex} />
    </div>
  );
}

function CommentsAndSuggestions(props: { pageIndex: number }) {
  const comments = usePdfComments();
  const { threads, setThreadHeight } = usePageCommentLayout(
    () => props.pageIndex
  );

  const isActiveThreadSelector = createSelector(comments.activeThreadId);

  const isSelectingThreadSelector = createSelector(comments.selectedThreadId);

  const commentTheme = (threadId: ThreadId | null) => {
    const isSelecting = isSelectingThreadSelector(threadId);
    let theme = {
      ...baseCommentTheme,
      text: {
        ...baseCommentTheme.text,
        base: isSelecting ? 'select-text!' : 'select-none',
      },
    };
    return theme;
  };

  const handleThreadMouseDown = (threadId: ThreadId) => (e: MouseEvent) => {
    e.stopPropagation();
    comments.selectThread(threadId);

    const handleMouseUp = (e: MouseEvent) => {
      e.stopPropagation();
      comments.activateThread(threadId);
      document.removeEventListener('mouseup', handleMouseUp, true);
    };
    document.addEventListener('mouseup', handleMouseUp, true);
  };

  const commentsContext = usePdfThreadCommentsContext(setThreadHeight);

  return (
    <CommentsContext.Provider value={commentsContext}>
      <Key each={threads()} by="threadId">
        {(root) => (
          <Thread
            comment={root()}
            layout={root().layout}
            isActive={isActiveThreadSelector(root().threadId)}
            theme={commentTheme(root().threadId)}
            handleMouseDown={handleThreadMouseDown(root().threadId)}
          />
        )}
      </Key>
    </CommentsContext.Provider>
  );
}

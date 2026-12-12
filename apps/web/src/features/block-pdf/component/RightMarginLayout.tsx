import type { PdfCommentColumn } from '@block-pdf/PdfViewer/comment-column';
import {
  BADGE_COLUMN_WIDTH,
  CARD_COLUMN_WIDTH,
  GUTTER_MARGIN,
  GUTTER_PX,
  MIN_RIGHT_COLUMN_WIDTH,
  THREAD_WIDTH,
} from '@block-pdf/signal/viewerThreeColumnLayout';
import { usePageCommentLayout } from '@block-pdf/store/comments/commentLayout';
import { usePdfThreadCommentsContext } from '@block-pdf/store/comments/threadContext';
import type { ThreadId } from '@core/comments/commentType';
import { MinimizedThread } from '@core/comments/MinimizedThreads';
import {
  baseCommentTheme,
  CommentsContext,
  Thread,
} from '@core/comments/Thread';
import { Key } from '@solid-primitives/keyed';
import {
  createMemo,
  createSelector,
  type JSX,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { usePdfComments } from '../context/pdf-comments-context';

const cardMarginStyle = {
  minWidth: `${MIN_RIGHT_COLUMN_WIDTH}px`,
  width: `${THREAD_WIDTH - GUTTER_MARGIN * 2}px`,
  right: `${-CARD_COLUMN_WIDTH}px`,
};

const badgeMarginStyle = {
  width: `${BADGE_COLUMN_WIDTH - GUTTER_PX}px`,
  left: `calc(100% + ${GUTTER_PX}px)`,
};

/** A card among badges ends where they do, over the page like their cards. */
const cardAmongBadgesStyle = {
  position: 'absolute',
  top: '0',
  right: '0',
  width: cardMarginStyle.width,
} as const;

export function RightMarginLayout(props: {
  pageIndex: number;
  column: PdfCommentColumn;
}) {
  const marginStyle = () =>
    props.column === 'badges' ? badgeMarginStyle : cardMarginStyle;
  return (
    <div
      class="rightMargin absolute top-0 z-pdf-comments pointer-events-auto [transition: width 0.05s linear, right 0.05s linear]"
      style={marginStyle()}
    >
      <CommentsAndSuggestions
        pageIndex={props.pageIndex}
        column={props.column}
      />
    </div>
  );
}

/** Runs a card's mousedown handling on the native event, before the viewer's. */
function NativeMouseDown(props: {
  onMouseDown: (e: MouseEvent) => void;
  children: JSX.Element;
}) {
  let ref!: HTMLDivElement;
  onMount(() => {
    const handler = props.onMouseDown;
    ref.addEventListener('mousedown', handler);
    onCleanup(() => ref.removeEventListener('mousedown', handler));
  });
  return <div ref={ref}>{props.children}</div>;
}

function CommentsAndSuggestions(props: {
  pageIndex: number;
  column: PdfCommentColumn;
}) {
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
        {(root) => {
          // A new comment keeps the first column it is laid out in until it
          // is posted or discarded: switching would remount its composer and
          // lose what was typed.
          const column = createMemo<PdfCommentColumn>(
            (kept) => (root().isNew && kept !== 'none' ? kept : props.column),
            'none'
          );
          const asBadge = () => column() === 'badges';
          const cardStyle = () =>
            props.column === 'badges' ? cardAmongBadgesStyle : undefined;
          return (
            <Show
              when={!asBadge()}
              fallback={
                <NativeMouseDown
                  onMouseDown={handleThreadMouseDown(root().threadId)}
                >
                  <MinimizedThread
                    comment={root()}
                    layout={root().layout}
                    isActive={isActiveThreadSelector(root().threadId)}
                    openWhileActive
                  />
                </NativeMouseDown>
              }
            >
              <div style={cardStyle()}>
                <Thread
                  comment={root()}
                  layout={root().layout}
                  isActive={isActiveThreadSelector(root().threadId)}
                  theme={commentTheme(root().threadId)}
                  handleMouseDown={handleThreadMouseDown(root().threadId)}
                />
              </div>
            </Show>
          );
        }}
      </Key>
    </CommentsContext.Provider>
  );
}

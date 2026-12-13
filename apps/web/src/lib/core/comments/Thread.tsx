import { URL_PARAMS as MD_URL_PARAMS } from '@block-md/constants';
import { ChannelInput } from '@channel/Input';
import { buildPostMessageSendPayload } from '@channel/Input/message-payload';
import { CollapseLongContentProvider } from '@channel/Message/context';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { createTheme } from '@core/component/LexicalMarkdown/theme';
import { UserIcon } from '@core/component/UserIcon';
import { MessageThreadById } from '@core/messages/MessageThread';
import { buildSimpleEntityUrl } from '@core/util/url';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import Check from '@icon/system/regular/check.svg';
import CheckCircle from '@icon/system/regular/check-circle.svg';
import { markdownToPlainText } from '@macro-inc/lexical-core';
import { usePatchThreadMutation } from '@queries/messages/mutations';
import { Button, Layer } from '@ui';
import type { EditorThemeClasses } from 'lexical';
import {
  type Accessor,
  createContext,
  createMemo,
  onCleanup,
  onMount,
  Show,
  useContext,
} from 'solid-js';
import {
  type CommentId,
  DRAFT_THREAD_ID,
  type Layout,
  type MessageCommentOperations,
  type Root,
  type ThreadId,
} from './commentType';
import { MeasureContainer } from './MeasureContainer';

export const baseCommentTheme = createTheme({
  root: 'text-base',
  text: {
    base: 'select-text',
  },
});

export const threadMeasureContainerId = (
  documentId: string,
  threadId: ThreadId
) => `comment-measure-container-${documentId}-${threadId}`;

export type CommentsContextType = {
  setActiveThread: (threadId: ThreadId | null) => void;
  setThreadHeight: (threadId: ThreadId, height: number) => void;
  canComment: Accessor<boolean>;
  isDocumentOwner: Accessor<boolean>;
  /** Comment writes through the shared message API. */
  messageOperations: MessageCommentOperations;
  documentId: string;
  documentType: 'md' | 'task' | 'snippet' | 'skill' | 'pdf' | 'write';
  highlightedCommentId: Accessor<CommentId | null>;
  /** Releases the comment-link highlight when the highlighted comment is clicked. */
  clearHighlightedComment?: () => void;
  /**
   * When set (the touch drawer), messages report their inline-edit state so
   * the host can hide its pinned reply composer while an edit is open.
   */
  setMessageEditing?: (commentId: CommentId, editing: boolean) => void;
};

export const CommentsContext = createContext<CommentsContextType>({
  setActiveThread: () => {},
  setThreadHeight: () => {},
  canComment: () => false,
  isDocumentOwner: () => false,
  messageOperations: { createComment: () => Promise.resolve(null) },
  documentId: '',
  documentType: 'md',
  highlightedCommentId: () => null,
});

type ThreadBodyProps = {
  comment: Root;
  isActive: boolean;
  theme?: EditorThemeClasses;
  /**
   * Suppress the in-thread reply input — the touch drawer pins its own
   * composer at the drawer bottom instead.
   */
  hideReplyInput?: boolean;
  /**
   * Render each message's actions as an always-visible ellipsis dropdown
   * instead of hover-revealed buttons (the touch drawer has no hover).
   */
  actionsDropdown?: boolean;
  /**
   * The host already draws a card — the floating margin thread. A draft's
   * composer drops its own card chrome so it does not read as a box inside a
   * box. The touch drawer leaves this off: there the composer sits on the
   * drawer body and its card is the only one.
   */
  flatComposer?: boolean;
};

/**
 * The content of a comment thread: the root comment with its replies and the
 * reply input, or the new-comment composer for a draft. Positioning-agnostic —
 * `Thread` wraps it in the floating margin card, and the touch comment drawer
 * renders it directly.
 */
/** Document threads render the shared message thread; a draft composes its root. */
export function ThreadBody(props: ThreadBodyProps) {
  const context = useContext(CommentsContext);
  const parent = () => ({ type: 'document' as const, id: context.documentId });
  const targetId = () => {
    const highlighted = context.highlightedCommentId();
    return typeof highlighted === 'string' ? highlighted : null;
  };
  const patchThread = usePatchThreadMutation();
  const resolved = () => !!props.comment.resolved;
  const setResolved = (value: boolean) =>
    patchThread.mutate({
      parent: parent(),
      rootId: String(props.comment.threadId),
      patch: { resolved: value },
    });
  // A resolved thread folds to one line unless it is the active thread (a
  // comment link activates its thread, so linked threads open too).
  const collapsed = () => resolved() && !props.isActive;

  return (
    <StaticMarkdownContext theme={props.theme ?? baseCommentTheme}>
      <Show
        when={!props.comment.isNew}
        fallback={
          <ChannelInput
            parent={parent()}
            flat={props.flatComposer}
            input={{ mode: 'reply', placeholder: 'Leave a comment...' }}
            onClose={() => context.setActiveThread(null)}
            onEscape={() => context.setActiveThread(null)}
            onSend={async (snapshot) => {
              const { thread_id: _threadId, ...message } =
                buildPostMessageSendPayload({ snapshot }).message;
              const created = await context.messageOperations.createComment({
                ...message,
                threadId: DRAFT_THREAD_ID,
              });
              // Throw on failure so the draft composer is not cleared and the
              // comment can be retried (createComment resolves null, not rejects).
              if (!created) throw new Error('Failed to post comment');
            }}
          />
        }
      >
        <Show
          when={!collapsed()}
          fallback={
            <ResolvedThreadSummary
              comment={props.comment}
              onOpen={() => context.setActiveThread(props.comment.threadId)}
            />
          }
        >
          <MessageThreadById
            parent={parent()}
            rootId={String(props.comment.threadId)}
            canWrite={context.canComment()}
            canModerate={context.isDocumentOwner()}
            monorail
            keyboardActive={props.isActive}
            hideReplyInput={props.hideReplyInput}
            onEditingChange={context.setMessageEditing}
            targetId={targetId()}
            onClearTarget={context.clearHighlightedComment}
            buildLink={(message) =>
              buildSimpleEntityUrl(
                { type: context.documentType, id: context.documentId },
                { [MD_URL_PARAMS.commentId]: message.id }
              )
            }
          />
          <Show when={resolved()}>
            <div class="mt-1 flex items-center gap-1.5 text-xs text-success">
              <CheckCircle class="size-3.5 shrink-0" />
              <span class="flex-1">Resolved</span>
              <Show when={context.canComment()}>
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => setResolved(false)}
                >
                  <ArrowCounterClockwise class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                  Reopen
                </Button>
              </Show>
            </div>
          </Show>
          <Show when={!resolved() && props.isActive && context.canComment()}>
            <div class="mt-1 flex justify-end">
              <Button
                size="xs"
                variant="ghost"
                onClick={(e: MouseEvent) => {
                  // The card's container re-activates the thread on click.
                  e.stopPropagation();
                  setResolved(true);
                  context.setActiveThread(null);
                }}
              >
                <Check class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                Resolve
              </Button>
            </div>
          </Show>
        </Show>
      </Show>
    </StaticMarkdownContext>
  );
}

/** The one-line stand-in for a resolved thread: who started it and how it began. */
function ResolvedThreadSummary(props: { comment: Root; onOpen: () => void }) {
  const preview = createMemo(() =>
    markdownToPlainText(props.comment.text).trim().replace(/\s+/g, ' ')
  );
  const replyCount = () =>
    props.comment.replyCount ?? props.comment.children.length;
  return (
    <button
      type="button"
      class="flex w-full min-w-0 items-center gap-2 rounded-lg px-1 py-0.5 text-left text-xs text-ink-extra-muted hover:bg-hover"
      aria-label="Show resolved comment"
      onClick={(e) => {
        e.stopPropagation();
        props.onOpen();
      }}
    >
      <CheckCircle class="size-4 shrink-0 text-success" />
      <UserIcon
        id={props.comment.owner}
        size="sm"
        suppressClick
        isDeleted={false}
      />
      <span class="min-w-0 flex-1 truncate">{preview()}</span>
      <Show when={replyCount() > 0}>
        <span class="shrink-0 tabular-nums">
          {`${replyCount()} ${replyCount() > 1 ? 'replies' : 'reply'}`}
        </span>
      </Show>
    </button>
  );
}

export function Thread(props: {
  comment: Root;
  layout: Layout;
  isActive: boolean;
  theme?: EditorThemeClasses;
  handleMouseDown?: (e: MouseEvent) => void;
  /** Ties the card to its anchored text; see `ThreadCard`. */
  highlight?: ThreadCardHighlight;
  /**
   * Nudge the active card toward its text (default). Turn it off where the
   * gap between text and margin is narrower than the nudge, or the active
   * card would cover the text beside it.
   */
  shiftWhenActive?: boolean;
}) {
  let measureContainerRef!: HTMLDivElement;

  onMount(() => {
    if (!props.handleMouseDown) return;
    const handleMouseDown = props.handleMouseDown;
    measureContainerRef.addEventListener('mousedown', handleMouseDown);
    onCleanup(() => {
      measureContainerRef.removeEventListener('mousedown', handleMouseDown);
    });
  });

  return (
    <MeasureContainer
      alignment="right"
      alignmentOffset={0}
      ref={measureContainerRef}
      top={props.layout.calculatedYPos}
      threadId={props.comment.threadId}
      isActive={props.isActive}
      transition={false}
    >
      <ThreadCard
        comment={props.comment}
        isActive={props.isActive}
        theme={props.theme}
        shifted={props.isActive && props.shiftWhenActive !== false}
        highlight={props.highlight}
      />
    </MeasureContainer>
  );
}

/**
 * How a card shows its tie to the anchored text: `active` draws the comment
 * color, `hovered` a neutral edge one step stronger than rest.
 */
export type ThreadCardHighlight = 'active' | 'hovered';

/** The floating card around a thread, placed by the margin or by a popover. */
export function ThreadCard(props: {
  comment: Root;
  isActive: boolean;
  theme?: EditorThemeClasses;
  width?: number;
  /** Nudge the active card toward the text it annotates. */
  shifted?: boolean;
  highlight?: ThreadCardHighlight;
}) {
  const context = useContext(CommentsContext);
  return (
    <Layer depth={2}>
      <div
        data-comment-thread={String(props.comment.threadId)}
        data-highlight={props.highlight}
        // note: pdf-pointer-event-reset is a strange one-off class that mostly normalizes
        // pointer-events: none vs. all inside the .pdfOverlayInner div.
        class="shrink-0 border bg-surface p-2 shadow-md rounded-xl shadow-drop-shadow portal-scope pointer-events-auto pdf-pointer-event-reset"
        classList={{
          'transition-[translate,border-color] duration-100': true,
          '-translate-x-8': props.shifted,
          'border-edge': !props.highlight,
          'border-comment/50': props.highlight === 'active',
          // On white the dark theme's 15% edge is barely a step past rest.
          'border-ink/15 light-mode:border-ink/30':
            props.highlight === 'hovered',
        }}
        style={{
          width: props.width ? `${props.width}px` : 'auto',
        }}
        onKeyDown={(e) => {
          if (e.key !== 'Escape' || e.defaultPrevented) return;
          e.preventDefault();
          context.setActiveThread(null);
        }}
      >
        {/* The card is narrow, so long comments fold behind "Show more". */}
        <CollapseLongContentProvider value={true}>
          <ThreadBody
            comment={props.comment}
            isActive={props.isActive}
            theme={props.theme}
            flatComposer
          />
        </CollapseLongContentProvider>
      </div>
    </Layer>
  );
}

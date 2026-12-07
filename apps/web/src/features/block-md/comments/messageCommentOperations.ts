import { useAnalytics } from '@app/lib/analytics/analytics-context';
import {
  DRAFT_THREAD_ID,
  isDraftThreadId,
  type MessageCommentOperations,
  type ThreadId,
} from '@core/comments/commentType';
import {
  COMMIT_COMMENT_MARK_COMMAND,
  SELECT_BLOCK_COMMENT_COMMAND,
} from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import { $getCommentMarkText } from '@macro-inc/lexical-core';
import { createCallback } from '@solid-primitives/rootless';
import { useMarkdownDocument } from '../context/markdown-document-context';
import { isBlockMark } from './blockComments';
import { useDeleteNewComments } from './commentOperations';
import type { Mark } from './commentType';
import {
  useCreateBlockMessageResource,
  useCreateMarkedMessageResource,
  useCreateMessageReplyResource,
} from './messageCommentsResource';

/** A draft posts a root anchored to its mark; anything else replies to that root. */
export function useCreateMessageComment(): MessageCommentOperations['createComment'] {
  const analytics = useAnalytics();
  const deleteNewComments = useDeleteNewComments();
  const createMarkedMessage = useCreateMarkedMessageResource();
  const createBlockMessage = useCreateBlockMessageResource();
  const createReply = useCreateMessageReplyResource();
  const { state } = useMarkdownDocument();
  const { comments: commentState, setCommentState } = state;
  const threads = commentState.threads;
  const marks = commentState.marks;
  const setMarks = (...args: unknown[]) =>
    (setCommentState as (...a: unknown[]) => void)('marks', ...args);
  const setActiveThread = (v: ThreadId | null) =>
    setCommentState('activeCommentThread', v);

  /**
   * A failed send rolls back its optimistic discussion; the draft comes back
   * so it can be sent again, unless another draft has opened meanwhile.
   */
  const restoreBlockDraft = (draftMark: Mark) => {
    const otherDraft = Object.values(marks).some(
      (mark) => mark && !mark.existsOnServer && mark.id !== draftMark.id
    );
    if (otherDraft) {
      if (!marks[draftMark.id]?.existsOnServer)
        setMarks(draftMark.id, undefined);
      return;
    }
    setMarks(draftMark.id, {
      ...draftMark,
      existsOnServer: false,
      isDraft: true,
      thread: undefined,
    });
    setActiveThread(DRAFT_THREAD_ID);
    state.editor.md.editor?.dispatchCommand(
      SELECT_BLOCK_COMMENT_COMMAND,
      draftMark.id
    );
  };

  return createCallback(async (info) => {
    const editor = state.editor.md.editor;
    analytics.track('comment_create', { blockType: 'md' });
    const { threadId, ...message } = info;

    if (!isDraftThreadId(threadId)) {
      return createReply({ ...message, thread_id: String(threadId) });
    }

    setActiveThread(threadId);
    const draft = threads[threadId];
    if (!draft) {
      console.error('Unable to comment');
      return null;
    }
    const anchorId = draft.anchorId;

    // A block discussion has no mark in the document to publish or commit.
    const blockMark = marks[anchorId];
    if (isBlockMark(blockMark)) {
      const draftMark: Mark = {
        ...blockMark,
        markNodes: { ...blockMark.markNodes },
        block: { ...blockMark.block },
      };
      // While it posts, choosing Comment on the block opens a new draft
      // instead of this one. The send shows the discussion optimistically
      // under the draft's id.
      setMarks(anchorId, 'isDraft', false);
      let response: Awaited<ReturnType<typeof createBlockMessage>>;
      try {
        response = await createBlockMessage(
          draftMark.block!,
          message.content,
          message.mentions,
          message.attachments
        );
      } catch (error) {
        restoreBlockDraft(draftMark);
        throw error;
      }
      // A draft opened, or another discussion chosen, while this one posted
      // keeps the selection.
      const active = commentState.activeCommentThread;
      const movedOn =
        (active !== null && active !== threadId && active !== response.id) ||
        (active === threadId &&
          threads[threadId] !== undefined &&
          threads[threadId]?.anchorId !== anchorId);
      // The posted discussion takes the draft's place once it loads.
      if (marks[anchorId] && !marks[anchorId].existsOnServer)
        setMarks(anchorId, undefined);
      if (!movedOn) {
        setActiveThread(response.id);
        editor?.dispatchCommand(SELECT_BLOCK_COMMENT_COMMAND, anchorId);
      }
      return response;
    }

    // Read the mark now rather than when the draft was made: what the comment
    // is about is whatever it still covers as the comment is posted.
    const publication = marks[anchorId]?.publication;
    const markedText =
      publication?.text() ||
      editor?.read(() => $getCommentMarkText(anchorId)) ||
      undefined;

    if (publication && !(await publication.publish())) return null;
    if (publication && marks[anchorId]?.publication !== publication)
      return null;

    const send = () =>
      createMarkedMessage(
        message.content,
        anchorId,
        markedText,
        message.mentions,
        message.attachments
      );
    const response = publication ? await publication.post(send) : await send();
    if (!response) return null;
    if (publication && marks[anchorId]?.publication !== publication)
      return response;

    if (marks[anchorId]) {
      setMarks(anchorId, 'existsOnServer', true);
      setMarks(anchorId, 'isDraft', false);
    }
    setActiveThread(response.id);
    editor?.dispatchCommand(COMMIT_COMMENT_MARK_COMMAND, {
      markId: anchorId,
    });
    deleteNewComments();
    return response;
  });
}

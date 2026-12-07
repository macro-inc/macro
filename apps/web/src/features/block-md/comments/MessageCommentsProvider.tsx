import { URL_PARAMS } from '@block-md/constants';
import {
  type CommentId,
  commentView,
  DRAFT_THREAD_ID,
  isRoot,
  type Reply,
  type Root,
  type ThreadId,
} from '@core/comments/commentType';
import {
  isWrapperWithIds,
  LexicalWrapperContext,
} from '@core/component/LexicalMarkdown/context/LexicalWrapperContext';
import { autoRegister } from '@core/component/LexicalMarkdown/plugins';
import {
  COMMENT_ON_BLOCK_COMMAND,
  commentPlugin,
  DELETE_COMMENT_COMMAND,
  MARK_SELECTED_COMMENT_COMMAND,
  SELECT_BLOCK_COMMENT_COMMAND,
} from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import { useParamNavigationCount } from '@core/component/ParamsProvider';
import { useUserId } from '@core/context/user';
import { createLinkTakeover } from '@core/messages/follow-message-link';
import {
  holdLinkedElement,
  jumpToLinkedElement,
} from '@core/messages/scroll-to-rendered-target';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { onElementConnect } from '@core/util/onElementConnect';
import type { LoroManager } from '@macro-inc/collaboration/collab/manager';
import {
  $getId,
  COLLABORATION_TAG,
  type CommentNode,
} from '@macro-inc/lexical-core';
import { Telemetry } from '@macro-inc/observability';
import {
  useDocumentBlockReactionMutation,
  useDocumentBlockReactions,
} from '@queries/block-reactions/reactions';
import {
  useMessageLink,
  useMessageRootsQuery,
} from '@queries/messages/document-messages';
import {
  newMessageId,
  usePatchThreadMutation,
} from '@queries/messages/mutations';
import { hasPostedComment } from '@queries/messages/posted-comment';
import { onThreadStateUpdated } from '@queries/messages/sync';
import type { MessageThread } from '@service-storage/messages';
import {
  $getNodeByKey,
  COMMAND_PRIORITY_EDITOR,
  COMMAND_PRIORITY_LOW,
  SELECTION_CHANGE_COMMAND,
} from 'lexical';
import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  onCleanup,
  untrack,
  useContext,
  type VoidComponent,
} from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { useMarkdownDocument } from '../context/markdown-document-context';
import {
  anchoredBlockIds,
  blockAnchorOf,
  blockMarkId,
  COMMENT_BLOCK_SELECTED_CLASS,
  isBlockMark,
  threadsOnRemovedBlocks,
} from './blockComments';
import { THREAD_DRAWER_HEIGHT } from './commentLayout';
import { useDeleteNewComments } from './commentOperations';
import type { Mark, ThreadStore } from './commentType';
import { createLocalCommentDraft } from './LocalCommentDraft';

function getHighlightThread(
  highlight: Mark
): { root: Root; replies: Reply[] } | null {
  const thread = highlight.thread;
  if (!thread) return null;

  const comments = thread.comments.map(commentView);
  const rootComment = comments[0];
  if (!rootComment) return null;
  const commentBase = {
    isNew: false,
    threadId: thread.threadId,
    rootId: rootComment.id,
    anchorId: highlight.id,
  };

  const replies: Reply[] = comments.slice(1).map((comment) => ({
    ...commentBase,
    ...comment,
  }));

  const root: Root = {
    ...commentBase,
    ...rootComment,
    children: replies.map((r) => r.id),
    replyCount: thread.replyCount,
    resolved: thread.isResolved,
  };

  return { root, replies };
}

/**
 * Comments read through the shared message API. Marks are bound to threads by
 * their stable mark id; the mark itself stores no thread reference.
 */
export const MessageCommentsProvider: VoidComponent<{
  activeComment?: Accessor<string | undefined>;
  loroManager: LoroManager;
}> = (props) => {
  const {
    documentId: getDocumentId,
    permissions,
    state,
    documentSource,
  } = useMarkdownDocument();
  const { comments: commentState, setCommentState } = state;
  const documentId = getDocumentId();
  const parent = () => ({ type: 'document' as const, id: documentId });
  const target = useMessageLink(parent, () => props.activeComment?.());
  const wrapper = useContext(LexicalWrapperContext);
  if (!isWrapperWithIds(wrapper)) {
    console.error('Cannot use comment plugin without node ids.');
    return null;
  }
  const { plugins, editor } = wrapper;

  const currentPeerId = () => props.loroManager.peerIdStr;

  // The shared comment state now lives on the markdown document context. These
  // shims preserve the legacy store/signal surface this provider reads and
  // writes, backed by that single shared state so the margin renders from it.
  const marks = commentState.marks;
  const setMarks = (...args: unknown[]) =>
    (setCommentState as (...a: unknown[]) => void)('marks', ...args);
  const commentsStore = {
    get get() {
      return commentState.comments;
    },
    set: (...args: unknown[]) =>
      (setCommentState as (...a: unknown[]) => void)('comments', ...args),
  };
  const threadStore = {
    get get() {
      return commentState.threads;
    },
    set: (...args: unknown[]) =>
      (setCommentState as (...a: unknown[]) => void)('threads', ...args),
  };
  const activeCommentThreadSignal = Object.assign(
    () => commentState.activeCommentThread,
    {
      set: (
        v: ThreadId | null | ((prev: ThreadId | null) => ThreadId | null)
      ) =>
        (setCommentState as (...a: unknown[]) => void)(
          'activeCommentThread',
          v
        ),
    }
  );
  const activeMarkIdsSignal = Object.assign(() => commentState.activeMarkIds, {
    set: (v: string[]) => setCommentState('activeMarkIds', v),
  });
  const highlightedCommentThreadsSignal = {
    set: (v: ThreadId[]) => setCommentState('highlightedCommentThreads', v),
  };
  // Keep every mounted mark available for server bindings, including a draft
  // from another peer or an older document version. This changes no document data.
  const [mountedMarks, setMountedMarks] = createStore<
    Record<string, Record<string, HTMLElement | undefined> | undefined>
  >({});
  const messageQuery = useMessageRootsQuery(parent);
  const commentThreadsData = () =>
    messageQuery.isSuccess ? (messageQuery.data ?? []) : [];
  const setCommentsInitialized = (v: boolean) =>
    setCommentState('commentMarksInitialized', v);
  const highlightedId = () => commentState.highlightedCommentId;
  const setHighlightedId = (v: CommentId | null) =>
    setCommentState('highlightedCommentId', v);
  const setActiveMarkIds = activeMarkIdsSignal.set;
  const canEdit = permissions.canEdit;
  const userId = useUserId();
  const patchThread = usePatchThreadMutation();
  // Pending commands, not a comment projection: metadata for an old root may
  // still be loading when its text is removed.
  const removedMarks = new Set<string>();

  const { reactions: blockReactions } = useDocumentBlockReactions(
    () => documentId
  );
  const blockReactionMutation = useDocumentBlockReactionMutation(
    () => documentId
  );

  // Elements of the blocks that whole-block discussions or reactions point
  // at, by durable block id; undefined while the block is not in the document.
  const [blockElements, setBlockElements] = createStore<
    Record<string, HTMLElement | undefined>
  >({});
  const anchoredBlocks = createMemo(
    () => [
      ...new Set([
        ...anchoredBlockIds(commentThreadsData()),
        ...blockReactions().map((block) => block.block_id),
      ]),
    ],
    undefined,
    {
      equals: (a, b) =>
        a.length === b.length && a.every((id, i) => id === b[i]),
    }
  );

  const blockElement = (blockId: string) => {
    const key = wrapper.mapping.idToNodeKeyMap.get(blockId);
    return (key && editor.getElementByKey(key)) || undefined;
  };

  const refreshBlockElements = (fromThisSession: boolean) => {
    // A draft follows its block when the block is turned into another type,
    // and goes with it when anyone deletes the block: there is nothing left
    // to post it to.
    for (const mark of untrack(() => Object.values(marks))) {
      if (!isBlockMark(mark) || mark.existsOnServer) continue;
      const element = blockElement(mark.block.blockId);
      if (element === mark.markNodes.block) continue;
      if (element) setMarks(mark.id, 'markNodes', 'block', element);
      else setMarks(mark.id, undefined);
    }
    const removed: string[] = [];
    const tracked = untrack(anchoredBlocks);
    // Let go of blocks nothing points at any more.
    for (const blockId of Object.keys(blockElements)) {
      if (!tracked.includes(blockId)) setBlockElements(blockId, undefined);
    }
    for (const blockId of tracked) {
      const element = blockElement(blockId);
      const previous = blockElements[blockId];
      if (previous === element) continue;
      if (previous && !element) removed.push(blockId);
      setBlockElements(blockId, element);
    }
    // Only the session that removed a block resolves its discussions; every
    // other session sees the removal arrive from collaboration.
    if (!fromThisSession || !canEdit()) return;
    for (const thread of threadsOnRemovedBlocks(
      untrack(commentThreadsData),
      removed
    )) {
      patchThread.mutate({
        parent: parent(),
        rootId: thread.id,
        patch: { resolved: true },
      });
    }
    // Reactions go with their block.
    const reacted = untrack(blockReactions);
    for (const blockId of removed) {
      if (!reacted.some((block) => block.block_id === blockId)) continue;
      blockReactionMutation.mutate({
        kind: 'clear',
        blockId,
        traceContext: Telemetry.captureContext(),
      });
    }
  };
  createEffect(on(anchoredBlocks, () => refreshBlockElements(false)));
  autoRegister(
    editor.registerUpdateListener(({ tags }) =>
      refreshBlockElements(!tags.has(COLLABORATION_TAG))
    )
  );

  const updateMarkPresentation = (
    node: CommentNode,
    element: HTMLElement,
    removedMarkId?: string
  ) => {
    const threads = commentThreadsData();
    const inactive = node.getIDs().every((id) => {
      const owners = threads.filter(
        (thread) =>
          thread.state.anchor?.type === 'markdown' &&
          thread.state.anchor.mark_id === id
      );
      // An overlapping live or unloaded comment keeps its highlight.
      if (owners.some((thread) => !thread.state.deleted_at)) return false;
      return (
        id === removedMarkId || owners.some((thread) => thread.state.deleted_at)
      );
    });
    element.toggleAttribute('data-comment-inactive', inactive);
    // Resolved discussions keep their range but drop the highlight; an
    // overlapping open or unloaded discussion keeps it.
    const resolved = node.getIDs().every((id) => {
      const live = threads.filter(
        (thread) =>
          thread.state.anchor?.type === 'markdown' &&
          thread.state.anchor.mark_id === id &&
          !thread.state.deleted_at
      );
      return live.length > 0 && live.every((thread) => thread.state.resolved);
    });
    element.toggleAttribute('data-comment-resolved', resolved);
  };

  const refreshMarkPresentation = (markId: string) =>
    editor.getEditorState().read(() => {
      for (const [key, element] of Object.entries(mountedMarks[markId] ?? {})) {
        const node = $getNodeByKey<CommentNode>(key);
        if (node && element) updateMarkPresentation(node, element);
      }
    });

  const removeThreadPlacement = (state: MessageThread['state']) => {
    if (!state.deleted_at && state.anchor !== null) return;
    const markIds =
      state.deleted_at && state.anchor?.type === 'markdown'
        ? [state.anchor.mark_id]
        : Object.values(marks)
            .filter((mark) => mark?.thread?.threadId === state.root_id)
            .map((mark) => mark!.id);
    for (const markId of markIds) {
      const mark = marks[markId];
      if (mark?.thread && mark.thread.threadId !== state.root_id) continue;
      removedMarks.delete(markId);
      setMarks(markId, undefined);
      if (isBlockMark(mark)) continue;
      // Viewers can hide a deleted highlight without writing the document.
      editor.getEditorState().read(() => {
        for (const [key, element] of Object.entries(
          mountedMarks[markId] ?? {}
        )) {
          const node = $getNodeByKey<CommentNode>(key);
          if (node && element) updateMarkPresentation(node, element, markId);
        }
      });
      // Only an editor's session writes the document, so it removes the
      // persisted mark, including for comments deleted while it was closed.
      if (state.deleted_at && canEdit())
        editor.dispatchCommand(DELETE_COMMENT_COMMAND, [markId, true]);
    }
  };
  onCleanup(
    onThreadStateUpdated((parent, state) => {
      if (parent.type === 'document' && parent.id === documentId)
        removeThreadPlacement(state);
    })
  );

  /** Communicates comment ready to block. */
  const initComments = () => setCommentsInitialized(true);

  const addCommentMark = (
    markId: string,
    markNode: CommentNode,
    markElement: HTMLElement,
    hasServerThread: boolean,
    isDraft: boolean,
    isLocal: boolean
  ) => {
    const markNodeKey = markNode.getKey();
    updateMarkPresentation(markNode, markElement);
    if (!mountedMarks[markId]) setMountedMarks(markId, {});
    setMountedMarks(markId, markNodeKey, markElement);
    const existing = marks[markId];

    if (existing) {
      if (existing.existsOnServer) markElement.classList.remove('draft');
      setMarks(markId, 'markNodes', markNodeKey, markElement);
      return;
    }

    if (isDraft && !isLocal) {
      return;
    }

    if (isDraft) {
      Telemetry.info('comment.draft.mounted', {
        'document.id': documentId,
        'comment.mark_id': markId,
      });
    }

    setMarks(markId, {
      id: markId,
      existsOnServer: hasServerThread,
      isDraft,
      markNodes: {
        [markNodeKey]: markElement,
      },
    });
  };

  const deleteNewComments = useDeleteNewComments();

  const detachRemovedThreads = () => {
    if (!canEdit()) return;
    for (const thread of commentThreadsData()) {
      const anchor = thread.state.anchor;
      if (anchor?.type !== 'markdown' || !removedMarks.has(anchor.mark_id))
        continue;
      removedMarks.delete(anchor.mark_id);
      // Undo can restore the range before a paged thread has loaded.
      if (Object.values(mountedMarks[anchor.mark_id] ?? {}).some(Boolean))
        continue;
      patchThread.mutate({
        parent: parent(),
        rootId: thread.id,
        patch: { detach_anchor: true },
      });
    }
  };

  const removeCommentMark = (
    markId: string,
    markNodeKey: string,
    lastRangeRemoved: boolean
  ) => {
    if (mountedMarks[markId]) {
      setMountedMarks(markId, markNodeKey, undefined);
      if (!Object.values(mountedMarks[markId] ?? {}).some(Boolean)) {
        setMountedMarks(markId, undefined);
      }
    }
    const existing = marks[markId];
    if (lastRangeRemoved && existing?.existsOnServer && canEdit()) {
      removedMarks.add(markId);
      detachRemovedThreads();
    }

    if (!existing) return;
    setMarks(markId, 'markNodes', markNodeKey, undefined);
    if (!Object.values(marks[markId]?.markNodes ?? {}).some(Boolean)) {
      setMarks(markId, undefined);
    }
  };

  // Remove the temporary draft comment when the active thread is cleared
  createEffect(() => {
    const activeThreadId = activeCommentThreadSignal();
    if (!activeThreadId) {
      deleteNewComments(false);
      editor.dispatchCommand(SELECT_BLOCK_COMMENT_COMMAND, null);
      return;
    }

    const thread = threadStore.get[activeThreadId];
    if (!thread) return;

    const markId = thread.anchorId;
    const existingMarkIds = untrack(activeMarkIdsSignal);
    if (
      existingMarkIds.length > 0 &&
      existingMarkIds.every((id) => id === markId)
    ) {
      return;
    }

    if (isBlockMark(untrack(() => marks[markId]))) {
      editor.dispatchCommand(SELECT_BLOCK_COMMENT_COMMAND, markId);
      return;
    }
    editor.dispatchCommand(MARK_SELECTED_COMMENT_COMMAND, [markId]);
  });

  // Sync active mark selections to thread signals
  createEffect(() => {
    const activeMarkIds = activeMarkIdsSignal();
    if (activeMarkIds.length === 0) {
      activeCommentThreadSignal.set(null);
      highlightedCommentThreadsSignal.set([]);
      return;
    }

    const threadIds: ThreadId[] = [];
    for (const id of activeMarkIds) {
      const mark = marks[id];
      if (!mark) continue;
      if (mark.thread == null) {
        activeCommentThreadSignal.set(DRAFT_THREAD_ID);
        return;
      } else {
        threadIds.push(mark.thread.threadId);
      }
    }

    // Keep an explicitly activated thread (e.g. the touch toolbar's
    // "Show comment") active while the caret still sits in its mark — this
    // effect re-runs on every editor update, and clobbering it would snap
    // the comment drawer shut right after it opens.
    activeCommentThreadSignal.set((current) =>
      current != null && threadIds.includes(current) ? current : null
    );
    highlightedCommentThreadsSignal.set(threadIds);
  });

  // A selected block discussion outlines its block, as a selected mark
  // highlights its text.
  createEffect(() => {
    const elements = commentState.activeMarkIds
      .map((id) => marks[id])
      .filter(isBlockMark)
      .map((mark) => mark.markNodes.block);
    for (const element of elements)
      element?.classList.add(COMMENT_BLOCK_SELECTED_CLASS);
    onCleanup(() => {
      for (const element of elements)
        element?.classList.remove(COMMENT_BLOCK_SELECTED_CLASS);
    });
  });

  // Compute visible comment threads from marks
  const highlightComments = createMemo(() => {
    const currentUserId = userId();
    const out: (Root | Reply)[] = [];
    for (const mark of Object.values(marks ?? {})) {
      if (!mark) continue;

      if (!mark.existsOnServer) {
        if (!currentUserId) {
          console.error('User ID not found');
          continue;
        }
        const rootComment: Root = {
          id: DRAFT_THREAD_ID,
          rootId: DRAFT_THREAD_ID,
          text: '',
          owner: currentUserId,
          author: currentUserId,
          createdAt: new Date(),
          isNew: true,
          children: [],
          replyCount: 0,
          threadId: DRAFT_THREAD_ID,
          anchorId: mark.id,
        };
        out.push(rootComment);
        continue;
      }

      const result = getHighlightThread(mark);
      if (!result) continue;
      out.push(result.root);
      result.replies.forEach((reply) => out.push(reply));
    }
    return out;
  });

  // Sync highlight comments to commentsStore and threadStore
  createEffect(() => {
    const setComments = commentsStore.set;
    const setThreads = threadStore.set;

    setComments(reconcile({}));

    const combinedComments = highlightComments() ?? [];
    const serverThreads: ThreadStore = {};

    for (const comment of combinedComments) {
      if (isRoot(comment)) {
        serverThreads[comment.threadId] = comment;
      }
      setComments(comment.id, comment);
    }

    setThreads(reconcile(serverThreads, { merge: true, key: 'id' }));
  });

  // Map server comment threads to mark metadata once marks are initialized
  createEffect(() => {
    if (!commentState.commentMarksInitialized) return;
    if (!messageQuery.isSuccess) return;

    detachRemovedThreads();

    const commentThreads = commentThreadsData() ?? [];
    const blockMarkIds = new Set<string>();
    const mappedAnchors = commentThreads.map((commentThread) => {
      const anchor = commentThread.state.anchor;
      if (commentThread.state.deleted_at) return undefined;
      const block = blockAnchorOf(commentThread);
      if (block) {
        const element = blockElements[block.blockId];
        if (!element) return undefined;
        const rootId = commentThread.state.root_id;
        const id = blockMarkId(block.blockId, rootId);
        blockMarkIds.add(id);
        const comments = [commentThread, ...commentThread.thread.preview];
        return {
          id,
          markNodes: { block: element },
          owner: commentThread.state.user_id,
          existsOnServer: true,
          isDraft: false,
          block: { ...block, rootId },
          thread: {
            threadId: rootId,
            rootId: comments[0].id,
            anchorId: id,
            comments,
            replyCount: commentThread.thread.reply_count,
            isResolved: commentThread.state.resolved,
          },
        } satisfies Mark;
      }
      if (anchor?.type !== 'markdown') {
        untrack(() => removeThreadPlacement(commentThread.state));
        return undefined;
      }
      const anchorId = anchor.mark_id;
      const sortedComments = [commentThread, ...commentThread.thread.preview];
      const rootComment = sortedComments[0];
      const markNodes = mountedMarks[anchorId];
      if (!markNodes) return undefined;

      const highlight: Mark = {
        id: anchorId,
        markNodes: markNodes ?? {},
        owner: commentThread.state.user_id,
        existsOnServer: true,
        isDraft: false,
        thread: {
          threadId: commentThread.state.root_id,
          rootId: rootComment.id,
          anchorId: anchorId,
          comments: sortedComments,
          replyCount: commentThread.thread.reply_count,
          isResolved: commentThread.state.resolved,
        },
      };

      return highlight;
    });

    // A block discussion leaves the margin with its block or its thread; a
    // draft stays until it is posted or discarded.
    // Untracked: the marks set below must not re-run this effect.
    untrack(() => {
      for (const mark of Object.values(marks)) {
        if (
          isBlockMark(mark) &&
          mark.existsOnServer &&
          !blockMarkIds.has(mark.id)
        )
          setMarks(mark.id, undefined);
      }
    });

    for (const anchor of mappedAnchors) {
      if (!anchor) continue;
      if (isBlockMark(anchor)) {
        setMarks(anchor.id, anchor);
        continue;
      }
      for (const element of Object.values(anchor.markNodes)) {
        element?.classList.remove('draft');
        element?.removeAttribute('data-comment-inactive');
      }
      untrack(() => refreshMarkPresentation(anchor.id));
      setMarks(anchor.id, anchor);
    }

    // Bind live owners first: a newer discussion may reuse a deleted mark ID.
    for (const thread of commentThreads) {
      const anchor = thread.state.anchor;
      // Retained identities recover deletes missed while the document was
      // closed, regardless of whether metadata or Loro marks arrive first.
      if (
        thread.state.deleted_at &&
        anchor?.type === 'markdown' &&
        mountedMarks[anchor.mark_id]
      )
        untrack(() => removeThreadPlacement(thread.state));
    }
  });

  // Navigate to the comment named by the URL `comment_id`, once per
  // navigation, after comments load. Latched on navigations of `comment_id`
  // (not `target.messageId()`, which also tracks the resolve query) so a
  // settling GET cannot re-arm and steal focus from a later user action such as
  // opening a thread or starting a draft, while a repeat click on a link to the
  // same comment still navigates. Once a link has navigated the block, a value
  // change without a navigation is the URL `comment_id` showing through after a
  // navigation that cleared it, and is not a request to go there.
  const commentNavigationCount = useParamNavigationCount(URL_PARAMS.commentId);
  const navigation = createMemo(
    on(
      [() => props.activeComment?.(), commentNavigationCount],
      ([comment, count], previous, current: number = 0) => {
        const [previousComment, previousCount] = previous ?? [];
        return count !== previousCount ||
          (count === 0 && comment !== previousComment)
          ? current + 1
          : current;
      }
    )
  );
  let handledNavigation: number | undefined;
  const takenOver = createLinkTakeover(() => String(navigation()));
  createEffect(() => {
    const rawComment = props.activeComment?.() ?? undefined;
    if (!rawComment || untrack(navigation) === handledNavigation) return;

    // The following reads resolve asynchronously; the effect re-runs and
    // completes the navigation once they are ready, then latches.
    const commentId = target.messageId() ?? undefined;
    if (!commentId) return;
    if (!commentState.commentMarksInitialized) return;
    // Marks are published during Lexical initialization, before its initial
    // selection and layout have settled. Keep the navigation pending until
    // the editor is ready to honor it.
    if (!state.editor.md.locationReady) return;

    const commentThreads = commentThreadsData() ?? [];
    const targetThread = commentThreads.find(
      (thread) => thread.id === target.rootId()
    );
    // Anchor metadata not loaded yet (e.g. a freshly posted root): wait for it
    // rather than dropping the link.
    if (targetThread && targetThread.state.anchor === undefined) return;
    if (targetThread && targetThread.state.anchor === null) {
      // Resolved as unanchored (a Discussion root): nothing to open in the margin.
      activeCommentThreadSignal.set(null);
      setHighlightedId(null);
      handledNavigation = untrack(navigation);
      return;
    }

    const comment =
      commentsStore.get[commentId] ?? commentsStore.get[target.rootId() ?? ''];
    if (!comment) return;
    const mark = marks[comment.anchorId];
    const firstEl = Object.values(mark?.markNodes ?? {}).find(
      (element) => element !== undefined
    );
    if (!firstEl) return;
    onElementConnect(firstEl, () => {
      handledNavigation = untrack(navigation);
      setHighlightedId(commentId);
      // A reader who scrolled, typed or pressed since the link opened keeps
      // their place; the comment is still highlighted and its thread opens.
      if (!takenOver(String(handledNavigation))) {
        // On touch the thread opens in a drawer over the window's bottom.
        jumpToLinkedElement(
          firstEl,
          isTouchDevice() ? THREAD_DRAWER_HEIGHT / 100 : 0
        );
        holdLinkedElement(firstEl);
      }
      activeCommentThreadSignal.set(comment.threadId);
    });
  });

  autoRegister(
    editor.registerCommand(
      SELECTION_CHANGE_COMMAND,
      () => {
        if (highlightedId() === null) return false;
        setHighlightedId(null);
        return false;
      },
      COMMAND_PRIORITY_LOW
    )
  );

  const localDraft = createLocalCommentDraft({
    userId,
    hasPostedComment: (markId) => hasPostedComment(documentId, markId),
    editor,
    manager: props.loroManager,
    mapping: wrapper.mapping,
    interactable: wrapper.isInteractable,
    source: () => {
      const source = documentSource();
      return source.type === 'sync' ? source.source : undefined;
    },
    add: (id, element, publication) => {
      setMarks(id, {
        id,
        existsOnServer: false,
        isDraft: true,
        owner: userId(),
        markNodes: { draft: element },
        publication,
      });
    },
    remove: (id) => {
      // A posted mark has its own mounted ranges by now.
      if (marks[id]?.existsOnServer)
        setMarks(id, 'markNodes', 'draft', undefined);
      else setMarks(id, undefined);
    },
  });

  autoRegister(
    editor.registerCommand(
      COMMENT_ON_BLOCK_COMMAND,
      (nodeKey) => {
        const owner = userId();
        if (!permissions.canComment() || !owner) return false;
        const node = $getNodeByKey(nodeKey);
        const blockId = node ? $getId(node) : null;
        const element = editor.getElementByKey(nodeKey);
        if (!node || !blockId || !element) return false;
        // Choosing Comment again on a block keeps the draft already open on
        // it. A draft being posted is no longer a draft.
        const open = Object.values(marks).find(
          (mark) =>
            isBlockMark(mark) &&
            mark.block.blockId === blockId &&
            !mark.existsOnServer &&
            mark.isDraft
        );
        if (open) {
          editor.dispatchCommand(SELECT_BLOCK_COMMENT_COMMAND, open.id);
          return true;
        }
        deleteNewComments();
        const rootId = newMessageId();
        const id = blockMarkId(blockId, rootId);
        setMarks(id, {
          id,
          existsOnServer: false,
          isDraft: true,
          owner,
          markNodes: { block: element },
          block: { blockId, blockType: node.getType(), rootId },
        });
        Telemetry.info('comment.block_draft.created', {
          'document.id': documentId,
          'comment.block_type': node.getType(),
        });
        editor.dispatchCommand(SELECT_BLOCK_COMMENT_COMMAND, id);
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    )
  );

  plugins.use(
    commentPlugin({
      ops: {
        add: addCommentMark,
        remove: removeCommentMark,
        setActiveIds: setActiveMarkIds,
        init: initComments,
      },
      peerId: currentPeerId,
      documentId,
      draft: localDraft,
    })
  );

  return <localDraft.Highlight />;
};

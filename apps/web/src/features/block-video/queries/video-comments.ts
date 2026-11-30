/**
 * A video's comments as Macro comments: document discussions
 * (`/dss/messages/document/<id>`), the store markdown, PDF, spreadsheet, and
 * design comments share. A thread at a moment carries `{ type: 'video', timeMs, region }`, the `video`
 * variant of the storage service's thread anchors (accepted only on a
 * video); a root with no anchor is a comment on the video as a whole.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import { markdownToPlainText } from '@macro-inc/lexical-core';
import { useMessageRootsQuery } from '@queries/messages/document-messages';
import { usePatchThreadMutation } from '@queries/messages/mutations';
import type { NewThreadAnchor } from '@service-storage/generated/schemas/newThreadAnchor';
import type { ThreadAnchor } from '@service-storage/generated/schemas/threadAnchor';
import type { MessageListItem } from '@service-storage/messages';
import { type Accessor, createMemo } from 'solid-js';
import type { VideoCommentAnchor, VideoCommentThread } from '../core/comments';

/** The moment a thread carries, or none for any other kind of anchor. */
export function videoAnchor(
  anchor: ThreadAnchor | null | undefined
): VideoCommentAnchor | null {
  if (anchor?.type !== 'video') return null;

  return { timeMs: anchor.timeMs, region: anchor.region ?? null };
}

/** The anchor a new thread at `anchor` is posted with. */
export function newVideoAnchor(anchor: VideoCommentAnchor): NewThreadAnchor {
  return { type: 'video', ...anchor };
}

/**
 * The player's summary of a root. `undefined` for a root anchored some other
 * way, or deleted with nothing left to read.
 */
export function videoThread(
  item: MessageListItem,
  name: (userId: string) => string
): VideoCommentThread | undefined {
  const anchored = item.state.anchor != null;
  const anchor = videoAnchor(item.state.anchor);
  if (anchored && !anchor) return undefined;

  const emptied = item.deleted_at && item.thread.reply_count === 0;
  if (item.state.deleted_at || emptied) return undefined;

  return {
    id: item.id,
    anchor,
    resolved: item.state.resolved,
    author: { id: item.sender_id, name: name(item.sender_id) },
    text: item.deleted_at
      ? ''
      : markdownToPlainText(item.content).trim().replace(/\s+/g, ' '),
    createdAt: Date.parse(item.created_at),
    replyCount: item.thread.reply_count,
  };
}

export function useVideoCommentSource(options: {
  documentId: Accessor<string>;
  displayName: (userId: string) => string;
}) {
  const parent = () => ({
    type: 'document' as const,
    id: options.documentId(),
  });
  const query = useMessageRootsQuery(parent);
  const patchThread = usePatchThreadMutation();

  // The adapter keeps loaded roots through a failed background refetch.
  const roots = () => query.data;
  const threads = createMemo(() =>
    roots().flatMap((item) => videoThread(item, options.displayName) ?? [])
  );

  return {
    parent,
    /** Whether the roots have loaded (a link resolves against them). */
    loaded: () => query.hasData,
    loading: () => query.isPending,
    /**
     * Never loaded and the read failed. Comments that loaded, even none of
     * them, outlive a failed background refetch.
     */
    failed: () => query.isError && !query.hasData,
    retry: () => fireAndForget(query.refetch(), 'video-comments'),
    root: (id: string) => roots().find((item) => item.id === id),
    threads,
    setResolved: async (rootId: string, resolved: boolean) => {
      await patchThread.mutateAsync({
        parent: parent(),
        rootId,
        patch: { resolved },
      });
    },
  };
}

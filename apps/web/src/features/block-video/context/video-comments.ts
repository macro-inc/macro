/**
 * Where a video's comments live and how they are written and shown, injected
 * by the host (Macro comments in the app, an in-memory store in the browser
 * fixture), so the player has no app dependencies. The player owns the
 * timeline, the list, and which thread is open; the store supplies the thread
 * and the composer inside them.
 */

import type { Accessor, Component } from 'solid-js';
import type { VideoCommentAnchor, VideoCommentThread } from '../core/comments';

export interface VideoCommentComposerProps {
  /**
   * Where the comment being written sits, read as it is sent: a moment, a
   * region of its frame, or `null` for the video as a whole.
   */
  anchor: () => VideoCommentAnchor | null;
  /** The comment was posted as a new thread. */
  onPosted: (threadId: string) => void;
  /** The person began writing, so playback holds the frame they mean. */
  onStartTyping: () => void;
}

export interface VideoCommentStore {
  /** Every thread on the video, as it is now. */
  threads: Accessor<VideoCommentThread[]>;
  /** The threads are being read for the first time. */
  loading: Accessor<boolean>;
  /** The threads could not be read; `retry` reads them again. */
  failed: Accessor<boolean>;
  retry: () => void;
  /** Whether this person may post, reply, and resolve. */
  canComment: Accessor<boolean>;
  setResolved: (threadId: string, resolved: boolean) => Promise<void>;
  /** A thread's comments with their replies and the reply box. */
  Thread: Component<{ threadId: string }>;
  /** The box that starts a thread. */
  Composer: Component<VideoCommentComposerProps>;
  /**
   * The thread of the comment a link opened. A new value each time a link is
   * followed.
   */
  linked?: Accessor<{ threadId: string } | undefined>;
}

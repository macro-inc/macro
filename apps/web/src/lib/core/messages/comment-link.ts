import { hasTimelineRoot } from '@queries/messages/timeline-entries';
import type {
  MessageParent,
  MessageTimelinePage,
} from '@service-storage/messages';
import type { Accessor } from 'solid-js';

/** The URL parameter a discussion link uses to name its message. */
export const COMMENT_LINK_PARAM = 'comment_id';

export type ConversationLinkResolution = {
  error: Accessor<unknown>;
  refetch: () => Promise<unknown>;
  latestPages?: Accessor<MessageTimelinePage[] | undefined>;
  messageId: Accessor<string | null | undefined>;
  rootId: Accessor<string | null>;
  resolved: Accessor<boolean>;
};

/**
 * Keeps an entity conversation on its already-loaded latest timeline (`around:
 * null`) whenever the linked message's root is already in those pages, instead
 * of switching to a cold `around: rootId` query key that blanks the rendered
 * discussion and refetches the same timeline window.
 */
export function createConversationTimelineWindow<TQuery>(options: {
  parent: Accessor<MessageParent>;
  targetId: Accessor<string | null | undefined>;
  useLink: (
    parent: Accessor<MessageParent>,
    target: Accessor<string | null | undefined>
  ) => ConversationLinkResolution;
  useTimeline: (
    parent: Accessor<MessageParent>,
    loadAroundMessageId: Accessor<string | null | undefined>,
    enabled: Accessor<boolean>
  ) => TQuery;
}) {
  const target = options.useLink(options.parent, options.targetId);
  const loadAround = () => {
    const root = target.rootId();
    if (!root) return null;
    return hasTimelineRoot(target.latestPages?.(), root) ? null : root;
  };
  const query = options.useTimeline(
    options.parent,
    loadAround,
    target.resolved
  );
  return { target, query, loadAround };
}

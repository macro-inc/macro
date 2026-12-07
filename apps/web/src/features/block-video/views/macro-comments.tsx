/**
 * The video's comment store in the app: Macro comments, shown and written
 * with the shared message thread and the discussion composer that markdown,
 * PDF, spreadsheet, and design comments use (replies, reactions, edits, mentions,
 * attachments, and copied links). A `comment_id` link opens its comment.
 */

import { t } from '@app/lib/i18n';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import {
  useParamNavigationCount,
  useUrlParams,
} from '@core/component/ParamsProvider';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { EntityConversationComposer } from '@core/messages/EntityConversation';
import { MessageThread } from '@core/messages/MessageThread';
import { buildSimpleEntityUrl } from '@core/util/url';
import { useMessageLink } from '@queries/messages/document-messages';
import { type Accessor, createMemo, createSignal, Show } from 'solid-js';
import type {
  VideoCommentComposerProps,
  VideoCommentStore,
} from '../context/video-comments';
import {
  newVideoAnchor,
  useVideoCommentSource,
} from '../queries/video-comments';

export function useMacroComments(options: {
  documentId: Accessor<string>;
  canComment: Accessor<boolean>;
  /** Delete other people's comments (the document's owner). */
  canModerate: Accessor<boolean>;
  displayName: (userId: string) => string;
}): VideoCommentStore {
  const source = useVideoCommentSource(options);
  const buildLink = (message: { id: string }) =>
    buildSimpleEntityUrl(
      { type: 'video', id: options.documentId() },
      { [COMMENT_LINK_PARAM]: message.id }
    );

  const params = useUrlParams({ commentId: COMMENT_LINK_PARAM });
  const navigation = useParamNavigationCount(COMMENT_LINK_PARAM);
  const target = useMessageLink(source.parent, params.commentId);

  /** Once per followed link, when its thread is known. */
  const linked = createMemo(
    () => {
      const rootId = target.rootId();
      if (!params.commentId() || !rootId || !source.loaded()) return undefined;

      return { key: navigation(), threadId: rootId };
    },
    undefined,
    { equals: (a, b) => a?.key === b?.key && a?.threadId === b?.threadId }
  );

  // Clicking the linked comment releases its highlight until the next link.
  const [cleared, setCleared] = createSignal<number>();
  const targetIn = (threadId: string) => {
    const link = linked();
    const targeted = link?.threadId === threadId && cleared() !== link.key;
    return targeted ? target.messageId() : null;
  };

  const Thread = (props: { threadId: string }) => (
    <StaticMarkdownContext>
      <Show when={source.root(props.threadId)}>
        {(root) => (
          <MessageThread
            data={root()}
            canWrite={options.canComment()}
            canModerate={options.canModerate()}
            targetId={targetIn(props.threadId)}
            onClearTarget={() => setCleared(linked()?.key)}
            buildLink={buildLink}
            monorail
          />
        )}
      </Show>
    </StaticMarkdownContext>
  );

  const Composer = (props: VideoCommentComposerProps) => (
    <StaticMarkdownContext>
      <EntityConversationComposer
        parent={source.parent()}
        placeholder={t('video.commentPlaceholder')}
        anchor={() => {
          const anchor = props.anchor();
          return anchor ? newVideoAnchor(anchor) : undefined;
        }}
        onStartTyping={props.onStartTyping}
        onSent={props.onPosted}
      />
    </StaticMarkdownContext>
  );

  return {
    threads: source.threads,
    loading: source.loading,
    failed: source.failed,
    retry: source.retry,
    canComment: options.canComment,
    setResolved: source.setResolved,
    Thread,
    Composer,
    linked,
  };
}

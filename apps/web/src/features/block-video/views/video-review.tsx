/**
 * A video under review on desktop: the player and the comments card side by
 * side as one group, as a saved call shows its recording and transcript, or
 * stacked in a pane too narrow for both. Comments are shown and hidden from
 * the player's controls and from the host's header.
 */

import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import CommentsIcon from '@icon/system/regular/chat-circle.svg';
import { Button, ButtonGroup, Layer } from '@ui';
import { createSignal, type ParentComponent, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { VideoCommentStore } from '../context/video-comments';
import { createVideoSession } from '../primitives/create-video-session';
import { CommentsPanel } from './shared/comments-panel';
import { VideoStage } from './shared/video-stage';

export function DesktopVideoReview(props: {
  videoUrl: string;
  comments: VideoCommentStore;
  /** Puts its children among the host header's actions. */
  headerActions?: ParentComponent;
}) {
  const [commentsShown, setCommentsShown] = createSignal(true);
  // A thread opened from the timeline or the frame is shown, even after the
  // comments were hidden.
  const session = createVideoSession(props.comments, {
    onReveal: () => setCommentsShown(true),
  });
  const toggleLabel = () =>
    commentsShown() ? t('video.hideComments') : t('video.showComments');
  const toggleComments = () => setCommentsShown((shown) => !shown);
  const openCount = () => session.review.countOf('open');

  return (
    <div class="@container/video size-full min-h-0">
      <Dynamic component={props.headerActions}>
        {/* Last among the header's actions, after Download. */}
        <HeaderActionGroup label={t('video.comments')} class="order-last">
          <ButtonGroup.Button
            variant="ghost"
            aria-label={toggleLabel()}
            aria-pressed={commentsShown()}
            tooltip={toggleLabel()}
            data-testid="video-comments-header-toggle"
            onClick={toggleComments}
          >
            <CommentsIcon class="size-4 shrink-0" />
            {t('video.comments')}
            <Show when={openCount()}>
              <span class="text-xs tabular-nums">{openCount()}</span>
            </Show>
          </ButtonGroup.Button>
        </HeaderActionGroup>
      </Dynamic>
      <div class="mx-auto flex size-full min-h-0 @[1108px]/video:max-w-[1640px] @[1108px]/video:flex-row flex-col @[1108px]/video:gap-7 gap-4 @[1108px]/video:px-10 @[760px]/video:px-10 px-6 py-4">
        <div class="min-h-0 min-w-0 flex-1">
          <VideoStage
            videoUrl={props.videoUrl}
            session={session}
            drawOnPausedFrame
            volumeLevel
          >
            <Button
              variant="ghost"
              size="sm"
              aria-label={toggleLabel()}
              aria-pressed={commentsShown()}
              tooltip={toggleLabel()}
              data-testid="video-comments-toggle"
              onClick={toggleComments}
            >
              <CommentsIcon class="size-4" />
              <span class="tabular-nums">{openCount()}</span>
            </Button>
          </VideoStage>
        </div>
        {/* Hidden, not unmounted: a comment being written stays written. */}
        <Layer offset={1}>
          <aside
            class="@[1108px]/video:h-auto h-[45%] @[1108px]/video:w-[480px] min-w-0 shrink-0 overflow-hidden rounded-2xl bg-surface light-mode:shadow-md light-mode:ring-1 light-mode:ring-edge-frame light-mode:ring-inset"
            classList={{ hidden: !commentsShown() }}
            aria-label={t('video.comments')}
          >
            <CommentsPanel review={session.review} />
          </aside>
        </Layer>
      </div>
    </div>
  );
}

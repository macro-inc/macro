/**
 * A video with its comments: the player, the timeline's comment marks, and
 * the comments panel. The one place that picks the desktop or the touch
 * view; hosts supply the playable URL and the comment store.
 */

import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { type ParentComponent, Show } from 'solid-js';
import type { VideoCommentStore } from './context/video-comments';
import { MobileVideoReview } from './views/mobile/video-review';
import { DesktopVideoReview } from './views/video-review';

export function VideoReview(props: {
  /** Absent for a format the browser can't play. */
  videoUrl: string | undefined;
  fileType: string | null | undefined;
  comments: VideoCommentStore;
  /**
   * Puts its children among the host header's actions; the desktop view
   * shows its Comments toggle there. Without it there is no header toggle.
   */
  headerActions?: ParentComponent;
}) {
  return (
    <Show
      when={props.videoUrl}
      fallback={
        <div
          class="flex size-full flex-col items-center justify-center gap-1 p-6 text-center text-ink-muted text-sm"
          role="status"
        >
          <span>{t('video.playbackUnsupported')}</span>
          <Show when={props.fileType}>
            {(fileType) => (
              <span class="text-xs">
                {t('video.playbackUnsupportedType', { fileType: fileType() })}
              </span>
            )}
          </Show>
        </div>
      }
    >
      {(videoUrl) => (
        <Show
          when={isTouchDevice()}
          fallback={
            <DesktopVideoReview
              videoUrl={videoUrl()}
              comments={props.comments}
              headerActions={props.headerActions}
            />
          }
        >
          <MobileVideoReview videoUrl={videoUrl()} comments={props.comments} />
        </Show>
      )}
    </Show>
  );
}

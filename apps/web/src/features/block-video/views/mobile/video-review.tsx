/**
 * A video under review on touch: the player above its comments. A region is
 * drawn only after choosing Mark a region, so a drag on the frame never
 * draws by accident.
 */

import { t } from '@app/lib/i18n';
import type { VideoCommentStore } from '../../context/video-comments';
import { createVideoSession } from '../../primitives/create-video-session';
import { CommentsPanel } from '../shared/comments-panel';
import { VideoStage } from '../shared/video-stage';

export function MobileVideoReview(props: {
  videoUrl: string;
  comments: VideoCommentStore;
}) {
  const session = createVideoSession(props.comments);

  return (
    <div class="flex size-full min-h-0 flex-col gap-3 mobile:px-3 px-5 pt-(--mobile-content-inset-top) pb-[calc(var(--mobile-content-inset-bottom,0px)+0.75rem)] [&>*]:[--mobile-content-inset-bottom:0px] [&>*]:[--mobile-content-inset-top:0px]">
      <div class="h-1/2 min-h-0 shrink-0">
        <VideoStage
          videoUrl={props.videoUrl}
          session={session}
          drawOnPausedFrame={false}
          // Phones and tablets set volume with their own keys.
          volumeLevel={false}
        />
      </div>
      <aside
        class="min-h-0 flex-1 overflow-hidden rounded-2xl bg-surface"
        aria-label={t('video.comments')}
      >
        <CommentsPanel review={session.review} />
      </aside>
    </div>
  );
}

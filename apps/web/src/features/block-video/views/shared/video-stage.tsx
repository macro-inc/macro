/**
 * The player: the frame with its regions, the timeline with its comment
 * marks, and the controls. The frame takes clicks (play and pause), drags
 * that draw a region, and the keyboard once it has focus.
 */

import { t } from '@app/lib/i18n';
import { RECORDING_PLAYBACK_RATES } from '@block-call/primitives/recording-playback';
import { toast } from '@core/component/Toast/Toast';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button } from '@ui';
import { createSignal, type JSX, Show } from 'solid-js';
import { CommentTimeline } from '../../components/comment-timeline';
import { PlayerControls } from '../../components/player-controls';
import { RegionLayer } from '../../components/region-layer';
import { frameRect, type Size } from '../../core/comments';
import type { VideoSession } from '../../primitives/create-video-session';

/** Seconds the arrow keys move playback. */
const SKIP_SECONDS = 5;

export function VideoStage(props: {
  videoUrl: string;
  session: VideoSession;
  /**
   * A drag on a paused frame draws a region without choosing the tool first.
   * Off where a drag is also how the page scrolls.
   */
  drawOnPausedFrame: boolean;
  /** The host's actions in the control row. */
  children?: JSX.Element;
}) {
  const session = () => props.session;
  const playback = () => session().playback;
  const review = () => session().review;

  const [stage, setStage] = createSignal<HTMLDivElement>();
  const stageSize = createElementSize(stage);
  // The frame's own pixel size, known once the video's metadata has loaded.
  const [videoSize, setVideoSize] = createSignal<Size>({ width: 0, height: 0 });
  const frame = () =>
    frameRect(
      { width: stageSize.width ?? 0, height: stageSize.height ?? 0 },
      videoSize()
    );

  const canDraw = () => {
    if (review().drawing()) return true;

    const paused = playback().paused();
    return props.drawOnPausedFrame && paused && review().store.canComment();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    // Controls inside the player keep their own keys.
    if (event.target !== event.currentTarget) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    switch (event.key) {
      case ' ':
      case 'k':
        playback().toggle();
        break;
      case 'ArrowLeft':
        playback().skip(-SKIP_SECONDS);
        break;
      case 'ArrowRight':
        playback().skip(SKIP_SECONDS);
        break;
      case ',':
        session().stepFrame(-1);
        break;
      case '.':
        session().stepFrame(1);
        break;
      case 'm':
        playback().toggleMute();
        break;
      case 'f':
        playback().fullscreen();
        break;
      case 'Escape':
        if (!review().drawing()) return;
        review().cancelRegion();
        break;
      default:
        return;
    }

    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <section
      ref={session().setPlayer}
      class="portal-scope flex size-full min-h-0 min-w-0 flex-col overflow-hidden rounded-2xl bg-panel outline-none fullscreen:rounded-none"
      aria-label={t('video.player')}
      tabIndex={0}
      data-testid="video-player"
      onKeyDown={onKeyDown}
    >
      <div
        ref={setStage}
        class="relative min-h-0 flex-1 select-none overflow-hidden"
      >
        <video
          ref={session().setVideo}
          class="absolute inset-0 size-full object-contain"
          playsinline
          autoplay
          preload="metadata"
          src={props.videoUrl}
          onLoadedMetadata={(event) =>
            setVideoSize({
              width: event.currentTarget.videoWidth,
              height: event.currentTarget.videoHeight,
            })
          }
          onError={() => toast.failure(t('video.playbackFailed'))}
        />
        <RegionLayer
          frame={frame()}
          regions={review().regions()}
          canDraw={canDraw()}
          onDraw={review().setRegion}
          onClick={() => {
            session().player()?.focus({ preventScroll: true });
            if (!review().drawing()) playback().toggle();
          }}
          onSelect={(threadId) => {
            const thread = review()
              .listed()
              .find((listed) => listed.id === threadId);
            if (thread) review().reveal(thread);
          }}
        />
        <Show when={review().drawing()}>
          {/* Only Cancel takes the pointer: a drag may start under the hint. */}
          <div
            class="menu-surface -translate-x-1/2 pointer-events-none absolute top-3 left-1/2 flex max-w-[calc(100%-1.5rem)] items-center gap-2 py-1 pr-1 pl-3 text-ink text-xs"
            data-testid="video-region-hint"
          >
            <span>{t('video.regionHint')}</span>
            <Button
              class="pointer-events-auto"
              variant="ghost"
              size="xs"
              onClick={() => review().cancelRegion()}
            >
              {t('video.cancelRegion')}
            </Button>
          </div>
        </Show>
      </div>
      <div class="flex shrink-0 flex-col gap-1 bg-surface/95 px-3 pt-1 pb-2">
        <CommentTimeline
          time={playback().time()}
          duration={playback().duration()}
          markers={review().markers()}
          openThread={review().openThread()}
          onSeek={playback().seek}
          onMarker={(marker) => {
            const [first] = marker.threads;
            if (first) review().reveal(first);
          }}
        />
        <PlayerControls
          playback={playback()}
          rates={RECORDING_PLAYBACK_RATES}
          onStepFrame={session().stepFrame}
          menuMount={playback().isFullscreen() ? session().player() : undefined}
        >
          {props.children}
        </PlayerControls>
      </div>
    </section>
  );
}

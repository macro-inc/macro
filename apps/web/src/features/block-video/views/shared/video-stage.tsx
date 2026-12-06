/**
 * The player: the frame with its regions, the timeline with its comment
 * marks, and the controls. The frame takes clicks (play and pause) and drags
 * that draw a region; the player takes the keyboard once it has focus.
 */

import { t } from '@app/lib/i18n';
import { RECORDING_PLAYBACK_RATES } from '@block-call/primitives/recording-playback';
import { toast } from '@core/component/Toast/Toast';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import type { ValidHotkey } from '@core/hotkey/types';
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
  /** Show a volume level beside mute. */
  volumeLevel: boolean;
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

  // The player's keys go through the app's hotkey engine, which sees every
  // key first. They apply while the player itself has focus; a button or the
  // scrubber inside it keeps its own keys.
  const [attachHotkeys, hotkeyScope] = useHotkeyDOMScope('video-player');
  const playerFocused = () => document.activeElement === session().player();
  const playerHotkey = (
    hotkey: ValidHotkey,
    description: () => string,
    run: () => void,
    condition: () => boolean = playerFocused
  ) =>
    registerHotkey({
      scopeId: hotkeyScope,
      hotkey,
      description,
      condition,
      keyDownHandler: () => {
        run();
        return true;
      },
    });

  playerHotkey(
    'space',
    () => (playback().paused() ? t('video.play') : t('video.pause')),
    () => playback().toggle()
  );
  playerHotkey(
    'arrowleft',
    () => t('video.skipBack'),
    () => playback().skip(-SKIP_SECONDS)
  );
  playerHotkey(
    'arrowright',
    () => t('video.skipForward'),
    () => playback().skip(SKIP_SECONDS)
  );
  playerHotkey(
    ',',
    () => t('video.previousFrame'),
    () => session().stepFrame(-1)
  );
  playerHotkey(
    '.',
    () => t('video.nextFrame'),
    () => session().stepFrame(1)
  );
  playerHotkey(
    'f',
    () => t('video.fullscreen'),
    () => playback().fullscreen()
  );
  playerHotkey(
    'escape',
    () => t('video.cancelRegion'),
    () => review().cancelRegion(),
    () => review().drawing()
  );

  return (
    <section
      ref={(element) => {
        session().setPlayer(element);
        attachHotkeys(element);
      }}
      class="portal-scope flex size-full min-h-0 min-w-0 flex-col overflow-hidden rounded-2xl bg-panel outline-none fullscreen:rounded-none"
      aria-label={t('video.player')}
      tabIndex={0}
      data-testid="video-player"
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
          volumeLevel={props.volumeLevel}
          menuMount={playback().isFullscreen() ? session().player() : undefined}
        >
          {props.children}
        </PlayerControls>
      </div>
    </section>
  );
}

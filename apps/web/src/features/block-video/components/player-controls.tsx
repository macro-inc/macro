/**
 * The player's control row: play, frame stepping, the clock, speed, sound
 * (mute, and a volume level where the host asks for one), and full screen, with the host's own actions after the clock.
 */

import { formatLocale, t } from '@app/lib/i18n';
import { formatVideoTimestamp } from '@core/util/duration';
import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import FullscreenIcon from '@icon/system/regular/corners-out.svg';
import PauseIcon from '@icon/system/regular/pause.svg';
import PlayIcon from '@icon/system/regular/play.svg';
import VolumeIcon from '@icon/system/regular/speaker-high.svg';
import MutedVolumeIcon from '@icon/system/regular/speaker-slash.svg';
import { Button, Dropdown, Slider } from '@ui';
import { For, type JSX, Show } from 'solid-js';

/** What the controls show of playback, and what they can ask of it. */
export interface PlayerControlsPlayback {
  time: () => number;
  duration: () => number;
  paused: () => boolean;
  muted: () => boolean;
  volume: () => number;
  rate: () => number;
  toggle: () => void;
  toggleMute: () => void;
  setVolume: (volume: number) => void;
  setRate: (rate: number) => void;
  fullscreen: () => void;
}

/** A playback rate as the interface language writes it: "1.25×", "1,25×". */
const rateLabel = (rate: number) =>
  t('video.rate', { rate: new Intl.NumberFormat(formatLocale()).format(rate) });

export function PlayerControls(props: {
  playback: PlayerControlsPlayback;
  rates: readonly number[];
  /** Moves one frame back (-1) or forward (1). */
  onStepFrame: (direction: -1 | 1) => void;
  /**
   * Show a volume level beside mute. Off where the device's own volume keys
   * are the only volume there is.
   */
  volumeLevel: boolean;
  /** Where menus mount, so they show inside a full-screen player. */
  menuMount: HTMLElement | undefined;
  /** The host's actions, before speed and sound. */
  children?: JSX.Element;
}) {
  const playback = () => props.playback;
  const silent = () => playback().muted() || playback().volume() === 0;
  const playLabel = () =>
    playback().paused() ? t('video.play') : t('video.pause');
  const muteLabel = () => (silent() ? t('video.unmute') : t('video.mute'));

  return (
    <div class="flex flex-wrap items-center gap-1" data-testid="video-controls">
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={playLabel()}
        tooltip={{ content: playLabel(), shortcut: 'Space' }}
        onClick={() => playback().toggle()}
      >
        <Show
          when={playback().paused()}
          fallback={<PauseIcon class="size-4" />}
        >
          <PlayIcon class="size-4" />
        </Show>
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t('video.previousFrame')}
        tooltip={{ content: t('video.previousFrame'), shortcut: ',' }}
        onClick={() => props.onStepFrame(-1)}
      >
        <CaretLeftIcon class="size-4" />
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t('video.nextFrame')}
        tooltip={{ content: t('video.nextFrame'), shortcut: '.' }}
        onClick={() => props.onStepFrame(1)}
      >
        <CaretRightIcon class="size-4" />
      </Button>
      <span class="mr-auto min-w-0 whitespace-nowrap px-1 text-ink text-xs tabular-nums">
        {formatVideoTimestamp(playback().time())}{' '}
        <span class="text-ink-muted">
          / {formatVideoTimestamp(playback().duration())}
        </span>
      </span>
      {props.children}
      <Dropdown placement="top-end">
        <Dropdown.Trigger
          variant="ghost"
          size="sm"
          aria-label={t('video.speed')}
          tooltip={t('video.speed')}
        >
          {rateLabel(playback().rate())}
        </Dropdown.Trigger>
        <Dropdown.Content mount={props.menuMount} class="min-w-32">
          <Dropdown.Group>
            <Dropdown.RadioGroup
              value={String(playback().rate())}
              onChange={(value) => playback().setRate(Number(value))}
            >
              <For each={props.rates}>
                {(rate) => (
                  <Dropdown.RadioItem value={String(rate)} closeOnSelect>
                    <span class="flex-1">{rateLabel(rate)}</span>
                    <Dropdown.ItemIndicator>
                      <CheckIcon class="size-3.5 text-accent" />
                    </Dropdown.ItemIndicator>
                  </Dropdown.RadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={muteLabel()}
        tooltip={muteLabel()}
        onClick={() => playback().toggleMute()}
      >
        <Show when={silent()} fallback={<VolumeIcon class="size-4" />}>
          <MutedVolumeIcon class="size-4" />
        </Show>
      </Button>
      <Show when={props.volumeLevel}>
        <Slider
          class="mx-2 w-20 shrink-0"
          aria-label={t('video.volume')}
          minValue={0}
          maxValue={1}
          step={0.05}
          value={[silent() ? 0 : playback().volume()]}
          onChange={(values) => playback().setVolume(values[0])}
          data-testid="video-volume"
        >
          <Slider.Track>
            <Slider.Fill />
            <Slider.Thumb
              class="border-border-secondary bg-[white]"
              aria-label={t('video.volume')}
            >
              <Slider.Input />
            </Slider.Thumb>
          </Slider.Track>
        </Slider>
      </Show>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t('video.fullscreen')}
        tooltip={t('video.fullscreen')}
        onClick={() => playback().fullscreen()}
      >
        <FullscreenIcon class="size-4" />
      </Button>
    </div>
  );
}

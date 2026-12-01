/**
 * The scrubber with a mark at every moment that has comments: hovering a
 * mark says who said what, and clicking it goes there.
 */

import { t } from '@app/lib/i18n';
import { formatVideoTimestamp } from '@core/util/duration';
import { Slider, Tooltip } from '@ui';
import { For } from 'solid-js';
import type { TimelineMarker } from '../core/comments';

function markerLabel(marker: TimelineMarker): string {
  const time = formatVideoTimestamp(marker.timeMs / 1000);
  const [first] = marker.threads;
  if (marker.threads.length === 1 && first) {
    return t('video.markerComment', {
      time,
      author: first.author.name,
      text: first.text,
    });
  }

  return t('video.markerComments', { time, count: marker.threads.length });
}

export function CommentTimeline(props: {
  /** Seconds. */
  time: number;
  /** Seconds; 0 until known. */
  duration: number;
  markers: TimelineMarker[];
  /** The open thread, whose mark stands out. */
  openThread: string | undefined;
  onSeek: (seconds: number) => void;
  onMarker: (marker: TimelineMarker) => void;
}) {
  const holdsOpen = (marker: TimelineMarker) =>
    marker.threads.some((thread) => thread.id === props.openThread);

  return (
    <div class="flex flex-col gap-0.5" data-testid="video-timeline">
      <div class="relative h-4">
        <For each={props.markers}>
          {(marker) => (
            <div
              class="-translate-x-1/2 absolute top-0 flex size-4 items-center justify-center"
              style={{ left: `${marker.position * 100}%` }}
            >
              <Tooltip label={markerLabel(marker)} placement="top">
                <button
                  type="button"
                  class="flex items-center justify-center rounded-full border-2 border-surface bg-accent font-semibold text-[9px] text-accent-contrast leading-none outline-none transition-transform not-touch:hover:scale-125 focus-visible:scale-125"
                  classList={{
                    'size-4': marker.threads.length > 1 || holdsOpen(marker),
                    'size-3': marker.threads.length === 1 && !holdsOpen(marker),
                  }}
                  aria-label={markerLabel(marker)}
                  data-testid="video-timeline-marker"
                  data-open={holdsOpen(marker) ? 'true' : 'false'}
                  onClick={() => props.onMarker(marker)}
                >
                  {marker.threads.length > 1 ? marker.threads.length : ''}
                </button>
              </Tooltip>
            </div>
          )}
        </For>
      </div>
      <Slider
        aria-label={t('video.position')}
        minValue={0}
        maxValue={props.duration || 1}
        step={0.05}
        value={[props.time]}
        onChange={(value) => props.onSeek(value[0])}
        disabled={!props.duration}
      >
        <Slider.Track>
          <Slider.Fill />
          <Slider.Thumb
            class="border-border-secondary bg-[white]"
            aria-label={t('video.position')}
            aria-valuetext={formatVideoTimestamp(props.time)}
          >
            <Slider.Input />
          </Slider.Thumb>
        </Slider.Track>
      </Slider>
    </div>
  );
}

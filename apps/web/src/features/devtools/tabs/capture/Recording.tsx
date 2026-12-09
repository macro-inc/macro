import '@posthog/rrweb/dist/style.css';
import type { DevtoolsClient } from '@app/lib/devtools';
import { formatVideoTimestamp } from '@core/util/duration';
import { fireAndForget } from '@core/util/fireAndForget';
import PauseIcon from '@icon/system/fill/pause-fill.svg';
import PlayIcon from '@icon/system/fill/play-fill.svg';
import { Telemetry } from '@macro-inc/observability';
import type { eventWithTime, Replayer } from '@posthog/rrweb';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, Slider } from '@ui';
import { Result, ResultAsync } from 'neverthrow';
import { createEffect, createSignal, onCleanup, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { z } from 'zod';
import { type EventColumn, EventTable } from '../../components/EventTable';
import { REPLAY_SOURCE, STILL_EVENTS } from '../../core/replay';

/** How often the shown time follows the player, in ms. */
const TICK_MS = 100;
/** How far an arrow key moves the position, in ms. */
const SEEK_STEP_MS = 1000;

/** The table lists every source's events, so each row names its source. */
export const TIMELINE_COLUMNS: EventColumn[] = [
  { header: 'Source', cell: (event) => event.source },
];

/** What rrweb's `resize` event carries: the size of the recorded page. */
const pageSizeSchema = z.object({ width: z.number(), height: z.number() });

const clock = (ms: number) => formatVideoTimestamp(ms / 1000);

/**
 * A capture's recording beside the events of every source. A click on an
 * event moves the recording to it, and the events up to the recording's
 * current time are marked. A still shows its one frame and no controls.
 *
 * `events` holds at least `STILL_EVENTS` events.
 */
export function Recording(props: {
  client: DevtoolsClient;
  events: eventWithTime[];
}) {
  const startedAt = props.events[0].timestamp;
  const still = props.events.length <= STILL_EVENTS;

  const [replayer, setReplayer] = createSignal<Replayer>();
  const [player, setPlayer] = createStore({
    failed: false,
    playing: false,
    /** Ms from the start of the recording. */
    time: 0,
    total: 0,
    /** The recorded page's size. The frame scales it down to fit. */
    page: { width: 0, height: 0 },
  });
  const [frame, setFrame] = createSignal<HTMLDivElement>();
  const frameSize = createElementSize(frame);

  // The tab can close while rrweb loads.
  let closed = false;
  onCleanup(() => {
    closed = true;
    replayer()?.destroy();
  });

  const fail = (error: unknown) => {
    Telemetry.error(error, { surface: 'devtools' });
    setPlayer('failed', true);
  };

  const load = async (root: HTMLDivElement) => {
    // rrweb is its own chunk: only a tab that replays a capture fetches it.
    const rrweb = await ResultAsync.fromPromise(
      import('@posthog/rrweb'),
      (error) => error
    );
    if (closed) return;
    if (rrweb.isErr()) return fail(rrweb.error);

    const built = Result.fromThrowable(
      () =>
        new rrweb.value.Replayer(props.events, {
          root,
          // The recorded page must not take the focus from devtools, and
          // its replay warnings must not land in the live console.
          triggerFocus: false,
          showWarning: false,
        }),
      (error) => error
    )();
    if (built.isErr()) return fail(built.error);

    const made = built.value;
    made.on('resize', (size) => {
      const page = pageSizeSchema.safeParse(size);
      if (page.success) setPlayer('page', page.data);
    });
    made.on('start', () => setPlayer('playing', true));
    made.on('pause', () => setPlayer('playing', false));
    made.on('finish', () => setPlayer('playing', false));
    setPlayer('total', made.getMetaData().totalTime);
    setReplayer(made);
  };

  if (!still) {
    const timer = setInterval(() => {
      const current = replayer()?.getCurrentTime();
      if (current !== undefined) {
        setPlayer('time', Math.min(Math.max(current, 0), player.total));
      }
    }, TICK_MS);
    onCleanup(() => clearInterval(timer));
  }

  // rrweb lays the page out at its recorded size, in a wrapper element.
  createEffect(() => {
    const wrapper = replayer()?.wrapper;
    const { width, height } = player.page;
    if (!wrapper || width === 0 || height === 0) return;

    const scale = Math.min(
      (frameSize.width ?? 0) / width,
      (frameSize.height ?? 0) / height,
      1
    );
    wrapper.style.position = 'absolute';
    wrapper.style.transformOrigin = 'top left';
    wrapper.style.transform = `scale(${scale})`;
  });

  const seek = (time: number) => {
    const to = Math.min(Math.max(time, 0), player.total);
    if (player.playing) replayer()?.play(to);
    else replayer()?.pause(to);
    setPlayer('time', to);
  };

  const toggle = () => {
    if (player.playing) {
      replayer()?.pause();
      return;
    }
    // At the end, Play starts again from the beginning.
    replayer()?.play(player.time >= player.total ? 0 : player.time);
  };

  return (
    <div class="flex min-h-0 flex-1 text-xs">
      <div class="flex min-w-0 flex-1 flex-col">
        <Show
          when={!player.failed}
          fallback={
            <p class="p-3 text-ink-muted">
              The recording could not be shown. The error was reported.
            </p>
          }
        >
          <div
            ref={(element) => {
              setFrame(element);
              fireAndForget(load(element), 'devtools');
            }}
            data-testid="replay-frame"
            class="relative min-h-0 flex-1 overflow-hidden"
          />
        </Show>
        <Show when={!still && !player.failed}>
          <div
            role="group"
            aria-label="Replay controls"
            class="flex shrink-0 items-center gap-2 border-t border-edge-muted px-2 py-1"
          >
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label={player.playing ? 'Pause' : 'Play'}
              disabled={!replayer()}
              onClick={toggle}
            >
              <Show
                when={player.playing}
                fallback={<PlayIcon class="size-3 shrink-0" />}
              >
                <PauseIcon class="size-3 shrink-0" />
              </Show>
            </Button>
            <Slider
              class="min-w-0 flex-1"
              minValue={0}
              maxValue={Math.max(player.total, 1)}
              step={SEEK_STEP_MS}
              value={[player.time]}
              disabled={!replayer()}
              onChange={([value]) => seek(value)}
            >
              <Slider.Track class="mx-1.5 my-0 h-1 w-auto">
                <Slider.Fill />
                <Slider.Thumb
                  class="size-3"
                  aria-label="Replay position"
                  aria-valuetext={`${clock(player.time)} of ${clock(player.total)}`}
                  // Home, End and the arrows seek here. They are not the
                  // app's list and pane shortcuts.
                  data-keyboard-input
                >
                  <Slider.Input aria-hidden="true" />
                </Slider.Thumb>
              </Slider.Track>
            </Slider>
            <span
              data-testid="replay-time"
              class="shrink-0 tabular-nums text-ink-muted"
            >
              {clock(player.time)} / {clock(player.total)}
            </span>
          </div>
        </Show>
      </div>
      <div class="flex min-h-0 w-1/2 flex-col border-l border-edge-muted">
        <EventTable
          client={props.client}
          source={REPLAY_SOURCE}
          columns={TIMELINE_COLUMNS}
          onSelect={still ? undefined : (event) => seek(event.at - startedAt)}
          marked={
            still ? undefined : (event) => event.at <= startedAt + player.time
          }
        />
      </div>
    </div>
  );
}

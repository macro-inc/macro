import type { Json } from '@app/lib/devtools';
import { makePersistedState } from '@app/lib/persistence';
import { fireAndForget } from '@core/util/fireAndForget';
import { redactLinkTokens } from '@core/util/telemetryUrl';
import { Telemetry } from '@macro-inc/observability';
import { createSignal } from 'solid-js';
import { z } from 'zod';
import type { CaptureMode } from '../core/capture';

/** rrweb's `EventType.Meta`. rrweb emits one just before every full snapshot. */
const META_EVENT = 4;
/** rrweb takes a new full snapshot this long after the last one. */
const CHECKOUT_MS = 60_000;
/** How far back the buffer reaches: two complete segments before the current one. */
const KEPT_MS = 2 * CHECKOUT_MS;
/**
 * How long the URL must be public again before recording resumes. The router
 * changes the URL before it swaps the page on Back, so for a moment a public
 * URL still shows the private page.
 */
const RESUME_AFTER_MS = 1000;
/** Where the user's choice to record is kept. */
const RECORDING_STORAGE_KEY = 'macro:devtools:capture:recording';

type RecordedEvent = { type: number; timestamp: number };

/** A full snapshot and the changes after it. rrweb can replay it alone. */
type Segment = { startedAt: number; events: string[]; bytes: number };

/**
 * The newest rrweb events, in segments. Events are kept as JSON text: its
 * length is their size, and it is smaller than the DOM tree it describes.
 */
export function createCaptureBuffer() {
  const segments: Segment[] = [];
  let newestAt = 0;

  return {
    add(event: RecordedEvent) {
      if (event.type === META_EVENT) {
        segments.push({ startedAt: event.timestamp, events: [], bytes: 0 });
        // By age, not by count: a still or a private page starts a segment
        // early, and must not push out the recording before it.
        while (
          segments.length > 1 &&
          segments[1].startedAt <= event.timestamp - KEPT_MS
        )
          segments.shift();
      }
      const current = segments.at(-1);
      // An event with no full snapshot before it cannot be replayed.
      if (!current) return;

      const text = JSON.stringify(event);
      current.events.push(text);
      current.bytes += text.length;
      newestAt = event.timestamp;
    },

    stats() {
      const oldestAt = segments.at(0)?.startedAt ?? newestAt;
      return {
        seconds: Math.round((newestAt - oldestAt) / 1000),
        events: segments.reduce((sum, { events }) => sum + events.length, 0),
        bytes: segments.reduce((sum, { bytes }) => sum + bytes, 0),
      };
    },

    /** `snapshot` gives the newest Meta event and the full snapshot after it. */
    events(mode: CaptureMode): Json[] {
      const texts =
        mode === 'recording'
          ? segments.flatMap(({ events }) => events)
          : (segments.at(-1)?.events.slice(0, 2) ?? []);
      return texts.map((text): Json => JSON.parse(text));
    },
  };
}

/**
 * Records the page with rrweb into a buffer. rrweb loads on the first
 * `start`, so a page that never records never fetches it.
 */
export function createRecorder(options: { isPrivatePage: () => boolean }) {
  const buffer = createCaptureBuffer();
  let session: { stop: () => void; takeFullSnapshot: () => void } | undefined;
  // Events wait one task before they reach the buffer: the router shows a
  // page before it sets its URL, so a private page's first changes arrive
  // while the URL still reads public.
  let pending: RecordedEvent[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Set while events are dropped for a private call page: its URL is a
  // credential and its content must not replay.
  let resumeAt: number | undefined;

  const dropPrivate = () => {
    pending = [];
    resumeAt = Date.now() + RESUME_AFTER_MS;
  };
  const commit = () => {
    clearTimeout(timer);
    timer = undefined;
    if (options.isPrivatePage()) return dropPrivate();
    for (const event of pending.splice(0)) buffer.add(event);
  };
  // Rises on every start and stop, so a slow load cannot start a recorder
  // that was stopped while it loaded.
  let generation = 0;

  const load = async () => {
    generation += 1;
    const started = generation;
    const { record } = await import('@posthog/rrweb-record');
    if (started !== generation) return;

    const stop = record({
      checkoutEveryNms: CHECKOUT_MS,
      maskAllInputs: true,
      emit(event) {
        if (options.isPrivatePage()) return dropPrivate();
        if (resumeAt !== undefined) {
          if (Date.now() < resumeAt) return;
          resumeAt = undefined;
          // The buffer lacks the changes dropped since, so it goes on from
          // a new full snapshot. rrweb emits it before this call returns.
          if (event.type !== META_EVENT) return record.takeFullSnapshot();
        }
        // The page URL in a Meta event can hold an invite or session token.
        if (event.type === META_EVENT)
          event.data.href = redactLinkTokens(event.data.href);
        pending.push(event);
        timer ??= setTimeout(commit);
      },
      // A failure in the recorder must not reach the app code it observes.
      errorHandler(error) {
        Telemetry.error(error, { surface: 'devtools' });
        return true;
      },
    });
    if (stop) session = { stop, takeFullSnapshot: record.takeFullSnapshot };
  };

  return {
    start() {
      if (!session) fireAndForget(load(), 'devtools');
    },
    /** Stops recording. The buffer keeps what it has. */
    stop() {
      generation += 1;
      session?.stop();
      session = undefined;
      commit();
    },
    stats: buffer.stats,
    /** A still gets a new full snapshot first, so it shows the page as it is now. */
    events(mode: CaptureMode) {
      if (mode === 'snapshot') session?.takeFullSnapshot();
      commit();
      return buffer.events(mode);
    },
  };
}

/**
 * Recording as the user's choice. The recorder starts only once the user has
 * turned recording on, in this visit or an earlier one: the choice is kept in
 * storage until they turn it off.
 *
 * `storage` is read on each use: where the browser blocks storage, reading
 * `localStorage` itself throws, and recording then stays off.
 */
export function createOptInRecording(
  recorder: { start: () => void; stop: () => void },
  storage: () => Pick<Storage, 'getItem' | 'setItem'>
) {
  const [on, storeOn] = makePersistedState(createSignal(false), {
    storages: {
      restore: () => {
        const stored = storage().getItem(RECORDING_STORAGE_KEY);
        if (stored === null) return undefined;
        const parsed = z.boolean().safeParse(JSON.parse(stored));
        return parsed.success ? parsed.data : undefined;
      },
      write: (value) =>
        storage().setItem(RECORDING_STORAGE_KEY, JSON.stringify(value)),
    },
  });
  if (on()) recorder.start();

  return {
    on,
    set(next: boolean) {
      storeOn(next);
      if (next) recorder.start();
      else recorder.stop();
    },
  };
}

import {
  createBrowserOfflineSignal,
  deviceLooksOffline,
} from '@core/util/connectivity';
import { fireAndForget } from '@core/util/fireAndForget';
import type {
  StartTimerMutation,
  StopTimerMutation,
} from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import { err, ok } from 'neverthrow';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from 'solid-js';
import { v7 as uuidv7 } from 'uuid';
import { elapsedSeconds, serverOffset } from '../core/timer-clock';
import type { TimerListsHost } from '../queries/planned-sessions';
import { refreshOnTimeTrackingChanges } from '../queries/time-tracking-changes';
import {
  createRunningTimerQuery,
  discardTimer,
  type RunningTimer,
  readRunningTimer,
  startTimer,
  stopTimer,
} from '../queries/timer';
import type { TimeWriteResult } from '../queries/write-result';

export type RunningTimerDependencies = {
  client: Accessor<Client>;
  /** Whether time tracking is on for this person. */
  enabled: Accessor<boolean>;
  /** The cache whose planned and logged lists a stop's reply edits. */
  host?: Accessor<TimerListsHost | undefined>;
};

const OFFLINE = {
  kind: 'refused',
  code: 'OFFLINE',
  message: 'Timer changes need a connection',
} as const;

const BUSY = {
  kind: 'refused',
  code: 'BUSY',
  message: 'Another timer change is in progress',
} as const;

/** `id` names the timer before the reply does, for a caller that must know it. */
type StartArgs = {
  id?: string;
  taskId: string;
  startedAt?: string;
  plannedSessionId?: string;
};
type StopArgs = { timerId: string; endedAt?: string; logAll?: boolean };

/**
 * A start from a session the server cannot use, before it ran anything: a
 * server older than `plannedSessionId` refuses the field, and a session gone
 * since this page read it (removed or logged elsewhere) is not found.
 */
function refusesSession(result: TimeWriteResult<unknown>): boolean {
  if (result.isOk() || result.error.kind !== 'refused') return false;
  const { code, message } = result.error;
  if (code === undefined) return message.includes('"plannedSessionId"');
  return code === 'NOT_FOUND' && message === 'planned session not found';
}

/** The timer writes, for use inside one exclusive change. */
export type TimerOps = {
  start: (
    args: StartArgs
  ) => Promise<TimeWriteResult<StartTimerMutation['startTimer']>>;
  stop: (
    args: StopArgs
  ) => Promise<TimeWriteResult<StopTimerMutation['stopTimer']>>;
  discard: (timerId: string) => Promise<TimeWriteResult<null>>;
};

/**
 * The person's one running timer, shared by every surface that shows it.
 * Its count runs on this device's clock, corrected by the server's, and
 * ticks once a second only while a timer runs. Timer writes are not queued:
 * offline they are refused, since the server's clock decides start and stop.
 */
export function createRunningTimer(dependencies: RunningTimerDependencies) {
  const query = createRunningTimerQuery(
    dependencies.enabled,
    dependencies.client
  );
  const browserOffline = createBrowserOfflineSignal();
  // The browser's events only prompt a fresh look; the native monitor decides
  // when it knows, as deviceLooksOffline does.
  const offline = () => {
    browserOffline();
    return deviceLooksOffline();
  };

  const offset = () => {
    const reading = query.serverClock();
    return reading ? serverOffset(reading.serverNow, reading.readAt) : 0;
  };

  const timerId = createMemo(() => query.timer()?.id);
  const [deviceNow, setDeviceNow] = createSignal(Date.now());
  createEffect(() => {
    if (!timerId()) return;
    const redraw = () => setDeviceNow(Date.now());
    redraw();
    // A hidden page's interval runs late, so the count catches up the moment
    // the page shows again rather than at its next tick.
    const tick = setInterval(redraw, 1000);
    document.addEventListener('visibilitychange', redraw);
    onCleanup(() => {
      clearInterval(tick);
      document.removeEventListener('visibilitychange', redraw);
    });
  });
  // The tick only makes a running count redraw; with no timer running the
  // device clock is still read fresh, so a stop time chosen then is current.
  const now = () => {
    deviceNow();
    return Date.now() + offset();
  };

  refreshOnTimeTrackingChanges(
    async (change) => {
      if (change.timer && dependencies.enabled()) await query.refetch();
    },
    async () => {
      if (dependencies.enabled()) await query.refetch();
    }
  );

  /**
   * A write that got no answer may still have landed, and its push may be
   * lost with it: read what the server holds, and count the write done when
   * the server holds what it asked for. Done this way it has no reply to
   * show (`data` is undefined). The write itself is never resent, since a
   * second start would stop and save the first.
   */
  async function settle<T>(
    result: TimeWriteResult<T>,
    landed: (timer: RunningTimer | undefined) => boolean
  ): Promise<TimeWriteResult<T>> {
    if (result.isOk() || result.error.kind !== 'failed') return result;
    // A refetch can settle on a copy from before the write, so ask the server
    // itself; the refetch only brings the screen up to date.
    const held = await readRunningTimer({ client: dependencies.client() });
    fireAndForget(query.refetch(), 'time-tracking');
    if (held.isErr() || !landed(held.value)) return result;
    return ok({ kind: 'committed', data: undefined });
  }

  const writes = () => ({
    client: dependencies.client(),
    host: dependencies.host?.(),
  });

  const ops: TimerOps = {
    start: async (args) => {
      const id = args.id ?? uuidv7();
      const timerWrites = writes();
      const started = await startTimer({ ...args, id }, timerWrites);
      // Without a session it can use, start the task's timer on its own.
      const result =
        args.plannedSessionId && refusesSession(started)
          ? await startTimer(
              { ...args, id, plannedSessionId: undefined },
              timerWrites
            )
          : started;
      return settle(result, (timer) => timer?.id === id);
    },
    stop: async (args) =>
      settle(
        await stopTimer(args, writes()),
        (timer) => timer?.id !== args.timerId
      ),
    discard: async (timerId) =>
      settle(
        await discardTimer({ timerId }, { client: dependencies.client() }),
        (timer) => timer?.id !== timerId
      ),
  };

  // One timer change at a time: a second one while another is in flight is
  // refused, so a double press or a press during Undo sends nothing.
  const [busy, setBusy] = createSignal(false);
  async function exclusive<T>(
    run: (timerOps: TimerOps) => Promise<TimeWriteResult<T>>
  ): Promise<TimeWriteResult<T>> {
    if (offline()) return err(OFFLINE);
    if (busy()) return err(BUSY);
    setBusy(true);
    try {
      return await run(ops);
    } finally {
      setBusy(false);
    }
  }

  return {
    timer: query.timer,
    /** Seconds the running timer has run, 0 when none runs. */
    seconds: () => {
      const timer = query.timer();
      return timer ? elapsedSeconds(timer.startedAt, now()) : 0;
    },
    /** The server's current time, as this device best knows it, in ms. */
    now,
    /**
     * The server has not answered this page's read of the running timer, so
     * a cached copy can still miss a timer started elsewhere.
     */
    pending: () => !query.answered(),
    /** A timer write is in flight. */
    busy,
    /** Timer writes need a connection. */
    offline,
    start: (args: StartArgs) => exclusive((timerOps) => timerOps.start(args)),
    stop: (args: StopArgs) => exclusive((timerOps) => timerOps.stop(args)),
    discard: (timerId: string) =>
      exclusive((timerOps) => timerOps.discard(timerId)),
    /** Several timer changes as one: no other timer change runs between them. */
    exclusive,
  };
}

export type RunningTimerState = ReturnType<typeof createRunningTimer>;

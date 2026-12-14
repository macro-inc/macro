import { Telemetry } from '@macro-inc/observability';
import { z } from 'zod';
import { frontendInstanceId } from './frontend-instance';
import { onPerfMark } from './perf-marks';

/**
 * Where a native phone launch last was, kept in local storage because it must
 * outlive the process: session storage and the native breadcrumbs end with
 * it, and a stalled app sends nothing itself. The next launch reports one
 * that ended while still on screen (frozen, crashed, or killed before it was
 * hidden) with its last route and boot or load phase.
 *
 * Code names and times only: never a URL, an id from the content, or account
 * data. Written on phase, route, focus and visibility changes and on a slow
 * heartbeat, never per frame.
 */
const KEY = 'macro-launch-checkpoint';
const HEARTBEAT_MS = 15_000;
const PROBE_MS = 1_000;
const STALL_THRESHOLD_MS = 2_000;
// Long enough for this launch's telemetry to leave before the record goes.
const REPORTED_AFTER_MS = 20_000;
const MAX_AGE_MS = 7 * 24 * 60 * 60_000;
const MAX_UNREPORTED = 3;
// Later marks overwrite the phase within milliseconds of the open starting.
const CACHE_OPEN_PREFIX = 'cache.native-open-';

const codeName = z.string().regex(/^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/);
const time = z.number().int().nonnegative();
const launchSchema = z.object({
  id: z.uuid(),
  nativeInstanceId: z.uuid().optional(),
  nativeReloadId: z.uuid().optional(),
  webVersion: z.string().max(64).optional(),
  startedAtMs: time,
  seenAtMs: time,
  visible: z.boolean(),
  focused: z.boolean().optional(),
  exited: z.boolean(),
  route: codeName.optional(),
  phase: codeName.optional(),
  phaseAtMs: time.optional(),
  cacheOpen: codeName.optional(),
  cacheOpenAtMs: time.optional(),
  longestStallMs: time.optional(),
  longestStallRoute: codeName.optional(),
  longestStallPhase: codeName.optional(),
  bundleReloadSource: codeName.optional(),
  bundleReloadFromVersion: z.string().max(64).optional(),
});
export type LaunchRecord = z.infer<typeof launchSchema>;
const checkpointSchema = z.object({
  current: launchSchema,
  unreported: z.array(launchSchema).max(MAX_UNREPORTED),
});
type Checkpoint = z.infer<typeof checkpointSchema>;

/** Ended on screen: no pagehide, and the page was visible when last seen. */
export function endedOnScreen(launch: LaunchRecord): boolean {
  return launch.visible && !launch.exited;
}

type Clock = () => number;
type Timers = {
  setInterval: (callback: () => void, ms: number) => unknown;
  clearInterval: (handle: unknown) => void;
  setTimeout: (callback: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
};

const BROWSER_TIMERS: Timers = {
  setInterval: (callback, ms) => window.setInterval(callback, ms),
  clearInterval: (handle) => window.clearInterval(handle as number),
  setTimeout: (callback, ms) => window.setTimeout(callback, ms),
  clearTimeout: (handle) => window.clearTimeout(handle as number),
};

function readCheckpoint(storage: Storage): Checkpoint | undefined {
  try {
    const parsed = checkpointSchema.safeParse(
      JSON.parse(storage.getItem(KEY) ?? 'null')
    );
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
}

export type LaunchCheckpoint = ReturnType<typeof startLaunchCheckpoint>;

let recordRoute: ((route: string) => void) | undefined;
let stopCurrent: (() => void) | undefined;

/** The route code name a pane navigated to; a no-op until a launch starts. */
export function recordLaunchRoute(route: string): void {
  recordRoute?.(route);
}

/** Starts this launch's record and keeps the previous ones still unreported. */
export function startLaunchCheckpoint({
  storage = localStorage,
  now = Date.now,
  elapsed = () => performance.now(),
  timers = BROWSER_TIMERS,
  visible = () => document.visibilityState === 'visible',
  focused = () => document.hasFocus(),
  webVersion = import.meta.env.__APP_VERSION__,
}: {
  storage?: Storage;
  now?: Clock;
  /** Monotonic, so a wall-clock correction never reads as a stall. */
  elapsed?: Clock;
  timers?: Timers;
  visible?: () => boolean;
  focused?: () => boolean;
  webVersion?: string;
} = {}) {
  stopCurrent?.();
  const startedAtMs = now();
  const saved = readCheckpoint(storage);
  const recent = (launch: LaunchRecord) =>
    launch.id !== frontendInstanceId &&
    startedAtMs - launch.seenAtMs <= MAX_AGE_MS;
  const previous = saved && recent(saved.current) ? saved.current : undefined;
  const pending = [
    ...(saved?.unreported.filter(recent) ?? []),
    ...(previous && endedOnScreen(previous) ? [previous] : []),
  ];
  const unreported = pending
    .filter(
      (launch, index) =>
        pending.findIndex((other) => other.id === launch.id) === index
    )
    .slice(-MAX_UNREPORTED);
  const parsedVersion = z.string().max(64).safeParse(webVersion);
  const checkpoint: Checkpoint = {
    current: {
      id: frontendInstanceId,
      webVersion: parsedVersion.success ? parsedVersion.data : undefined,
      startedAtMs,
      seenAtMs: startedAtMs,
      visible: visible(),
      focused: focused(),
      exited: false,
      phase: 'launch.started',
      phaseAtMs: startedAtMs,
    },
    unreported,
  };
  let active = true;
  const write = () => {
    if (!active) return;
    try {
      storage.setItem(KEY, JSON.stringify(checkpoint));
    } catch {
      // Storage restrictions must not affect the app.
    }
  };
  const seen = () => {
    checkpoint.current.seenAtMs = now();
    write();
  };

  let lastProbe = elapsed();
  let lastHeartbeat = lastProbe;
  // A phase change can run before the overdue timer. Attribute the gap to
  // the work that just finished, then consume it so the timer cannot repeat it.
  const recordStall = (at: number) => {
    const late = at - lastProbe - PROBE_MS;
    const current = checkpoint.current;
    if (
      late <= STALL_THRESHOLD_MS ||
      current.exited ||
      !current.visible ||
      !visible()
    )
      return;
    lastProbe = at;
    const duration = Math.round(late);
    if (duration > (current.longestStallMs ?? 0)) {
      current.longestStallMs = duration;
      current.longestStallRoute = current.route;
      current.longestStallPhase = current.phase;
    }
    seen();
    lastHeartbeat = at;
    Telemetry.recordSample(
      'native.webview.stall',
      {
        'route.id': current.route,
        'launch.phase': current.phase,
        'stall.duration_ms': duration,
      },
      current.seenAtMs
    );
  };
  const probe = () => {
    const at = elapsed();
    recordStall(at);
    lastProbe = at;
    // Sample every second, but keep healthy storage writes on the slow beat.
    if (
      at - lastHeartbeat >= HEARTBEAT_MS &&
      visible() &&
      !checkpoint.current.exited
    ) {
      lastHeartbeat = at;
      seen();
    }
  };
  const visibility = () => {
    // A hidden page's timers stop; its gap is not a stall.
    lastProbe = elapsed();
    lastHeartbeat = lastProbe;
    checkpoint.current.visible = visible();
    seen();
  };
  // A force quit from the app switcher may leave the page visible; losing
  // focus first is the hint that tells it from a freeze.
  const focus = () => {
    checkpoint.current.focused = focused();
    seen();
  };
  const pagehide = () => {
    checkpoint.current.exited = true;
    seen();
  };
  const pageshow = (event: PageTransitionEvent) => {
    if (!event.persisted) return;
    checkpoint.current.exited = false;
    visibility();
  };
  const phase = (name: string) => {
    if (!codeName.safeParse(name).success) return;
    recordStall(elapsed());
    const at = now();
    checkpoint.current.phase = name;
    checkpoint.current.phaseAtMs = at;
    if (name.startsWith(CACHE_OPEN_PREFIX)) {
      checkpoint.current.cacheOpen = name;
      checkpoint.current.cacheOpenAtMs = at;
    }
    checkpoint.current.seenAtMs = at;
    write();
  };
  const route = (name: string) => {
    if (!codeName.safeParse(name).success) return;
    recordStall(elapsed());
    checkpoint.current.route = name;
    seen();
  };

  const beat = timers.setInterval(probe, PROBE_MS);
  const settling = new Set<unknown>();
  const stopMarks = onPerfMark(phase);
  recordRoute = route;
  write();
  document.addEventListener('visibilitychange', visibility);
  window.addEventListener('focus', focus);
  window.addEventListener('blur', focus);
  window.addEventListener('pagehide', pagehide);
  window.addEventListener('pageshow', pageshow);

  const dispose = () => {
    active = false;
    timers.clearInterval(beat);
    for (const timer of settling) timers.clearTimeout(timer);
    settling.clear();
    stopMarks();
    if (recordRoute === route) recordRoute = undefined;
    document.removeEventListener('visibilitychange', visibility);
    window.removeEventListener('focus', focus);
    window.removeEventListener('blur', focus);
    window.removeEventListener('pagehide', pagehide);
    window.removeEventListener('pageshow', pageshow);
  };
  stopCurrent = dispose;

  return {
    dispose,
    /** The launch before this one, however it ended. */
    previous,
    /** Earlier launches that ended on screen and were not reported yet. */
    unreported: (): readonly LaunchRecord[] => [...checkpoint.unreported],
    /**
     * Ties this launch to its native process. The native updater makes a new
     * reload id for each bundle switch it dispatches, and a WebContent
     * recovery makes none, so a reload whose id this process's previous
     * document did not see is the switch.
     */
    noteNativeStart(start: {
      nativeInstanceId: string | undefined;
      bundleReloadId: string | undefined;
      bundleReloadSource: string | undefined;
      reloaded: boolean;
    }) {
      const instance = z.uuid().safeParse(start.nativeInstanceId);
      if (instance.success) checkpoint.current.nativeInstanceId = instance.data;
      const reloadId = z.uuid().safeParse(start.bundleReloadId);
      if (reloadId.success) checkpoint.current.nativeReloadId = reloadId.data;
      const sameProcess =
        previous?.nativeInstanceId !== undefined &&
        previous.nativeInstanceId === checkpoint.current.nativeInstanceId;
      const source = codeName.safeParse(start.bundleReloadSource);
      const switched =
        start.reloaded &&
        reloadId.success &&
        (!sameProcess || previous?.nativeReloadId !== reloadId.data);
      if (switched && source.success) {
        checkpoint.current.bundleReloadSource = source.data;
        if (sameProcess)
          checkpoint.current.bundleReloadFromVersion = previous?.webVersion;
      }
      write();
      return checkpoint.current;
    },
    /**
     * Drops reported launches once this one has outlived its telemetry
     * flush; a launch that stalls before then reports them again, under the
     * same ids.
     */
    markReported(ids: readonly string[]) {
      if (!ids.length) return;
      const timer = timers.setTimeout(() => {
        settling.delete(timer);
        checkpoint.unreported = checkpoint.unreported.filter(
          (launch) => !ids.includes(launch.id)
        );
        write();
      }, REPORTED_AFTER_MS);
      settling.add(timer);
    },
  };
}

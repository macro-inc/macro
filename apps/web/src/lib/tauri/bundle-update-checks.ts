import {
  type BundleCheck,
  type BundleCheckOutcome,
  type BundleCheckTrigger,
  reportBundleCheck,
} from '@app/observability/native-bundle-check';
import { fireAndForget } from '@core/util/fireAndForget';
import { onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import { invoke } from './invoke';
import type { BundleUpdateStatus } from './TauriProvider';

/**
 * How long after the last web bundle check the desktop app checks again
 * while it runs. The native updater checks only when it starts, so without
 * this an app left open never hears of a production deploy.
 */
export const BUNDLE_CHECK_INTERVAL_MS = 30 * 60_000;
/**
 * How long after the last check bringing the window to the front, or waking
 * the computer, checks again.
 */
export const BUNDLE_RETURN_CHECK_GAP_MS = 10 * 60_000;
/** How often the page reads the clock. */
export const BUNDLE_CHECK_TICK_MS = 60_000;
/**
 * Time a tick takes beyond its interval that means the computer slept (or
 * the page's timers were held while it was hidden).
 */
const SLEEP_THRESHOLD_MS = 30_000;

type StatusName = BundleUpdateStatus['status'];

/** Whether a check may start now: none is running and no update waits. */
function canStartCheck(status: StatusName): boolean {
  return match(status)
    .with('Idle', 'NoUpdateNeeded', 'Error', () => true)
    .with(
      'CheckingForUpdate',
      'UpdateFound',
      'WaitingForWifi',
      'Downloading',
      'Unzipping',
      'ClearRequired',
      'NativeUpdateRequired',
      'Completed',
      () => false
    )
    .exhaustive(() => false);
}

/** How a status ends a check; unset while the check runs or for Idle. */
function outcomeOf(status: StatusName): BundleCheckOutcome | undefined {
  return match(status)
    .with('NoUpdateNeeded', () => 'up_to_date' as const)
    .with('Completed', () => 'update_ready' as const)
    .with('NativeUpdateRequired', () => 'native_update_required' as const)
    .with('ClearRequired', () => 'clear_required' as const)
    .with('WaitingForWifi', () => 'waiting_for_wifi' as const)
    .with('Error', () => 'failed' as const)
    .with(
      'Idle',
      'CheckingForUpdate',
      'UpdateFound',
      'Downloading',
      'Unzipping',
      () => undefined
    )
    .exhaustive(() => undefined);
}

function isRunning(status: StatusName): boolean {
  return match(status)
    .with(
      'CheckingForUpdate',
      'UpdateFound',
      'Downloading',
      'Unzipping',
      () => true
    )
    .otherwise(() => false);
}

export type BundleUpdateChecksDeps = {
  /** The wall clock, in milliseconds since the epoch. */
  now: () => number;
  /** The bundle updater's latest status. */
  status: () => BundleUpdateStatus;
  /** Whether a check must not start now (Restart to update is preparing). */
  paused: () => boolean;
  /** Whether the computer has a network connection (`navigator.onLine`). */
  online: () => boolean;
  /** Asks the native updater to check. */
  startCheck: () => Promise<void>;
  report: (check: BundleCheck) => void;
};

type RequestedCheck = {
  trigger: BundleCheckTrigger;
  startedAtMs: number;
};

type RunningCheck = {
  trigger: BundleCheckTrigger;
  startedAtMs: number;
  downloaded: boolean;
  partial: boolean;
};

/**
 * Schedules desktop web bundle checks while the app runs, and reports every
 * check it sees. Times come from the wall clock, so time asleep counts.
 * Schedules nothing until the page has seen a check: one the native updater
 * started by itself, or one asked for by hand.
 */
export function createBundleUpdateChecks(deps: BundleUpdateChecksDeps) {
  // The startup check runs as the page loads, so it counts as the last check.
  let lastCheckAtMs = deps.now();
  let lastTickAtMs = lastCheckAtMs;
  // The check this page asked for that the updater hasn't started yet.
  let requested: RequestedCheck | undefined;
  let running: RunningCheck | undefined;
  let seenCheck = false;
  // The computer woke and its check waits for the network to come back: a
  // check sent as it wakes hangs on a connection that is gone.
  let wakePending = false;

  function since(lastMs: number): number {
    const elapsed = deps.now() - lastMs;
    // A last check in the future means the clock was set back: it's due.
    return elapsed < 0 ? Number.POSITIVE_INFINITY : elapsed;
  }

  function start(trigger: BundleCheckTrigger) {
    // Builds that don't update by themselves (debug, recording) never check
    // on their own, so until someone checks by hand this page doesn't either.
    if (!seenCheck) return;
    if (deps.paused() || !canStartCheck(deps.status().status)) return;
    const request: RequestedCheck = { trigger, startedAtMs: deps.now() };
    requested = request;
    lastCheckAtMs = request.startedAtMs;
    fireAndForget(
      (async () => {
        try {
          await deps.startCheck();
        } catch (error) {
          // Refused before the updater said anything: report it here, unless
          // a check the updater did start took this request.
          if (requested === request) {
            requested = undefined;
            deps.report({
              ...request,
              outcome: 'failed',
              endedAtMs: deps.now(),
              downloaded: false,
              partial: false,
            });
          }
          throw error;
        }
      })(),
      'bundle-update'
    );
  }

  /**
   * Runs once a tick: checks on the interval, or on the first tick after
   * waking that finds the computer online. The tick that sees the wake only
   * marks it, so the network has a tick's time to come back.
   */
  function tick() {
    const slept =
      since(lastTickAtMs) > BUNDLE_CHECK_TICK_MS + SLEEP_THRESHOLD_MS;
    lastTickAtMs = deps.now();
    const sinceCheck = since(lastCheckAtMs);
    if (slept) {
      wakePending = sinceCheck >= BUNDLE_RETURN_CHECK_GAP_MS;
      return;
    }
    if (!deps.online()) return;
    if (wakePending) {
      wakePending = false;
      start('wake');
    } else if (sinceCheck >= BUNDLE_CHECK_INTERVAL_MS) start('timer');
  }

  /** The window came to the front. */
  function focus() {
    // Just woken, the wake check comes on a later tick, once the network is.
    if (wakePending || !deps.online()) return;
    if (since(lastCheckAtMs) >= BUNDLE_RETURN_CHECK_GAP_MS) start('focus');
  }

  /** Follows the updater's status to time and report each check. */
  function observe(status: BundleUpdateStatus) {
    const name = status.status;
    if (name === 'CheckingForUpdate' || (!running && isRunning(name))) {
      running = {
        trigger: requested?.trigger ?? (seenCheck ? 'other' : 'startup'),
        startedAtMs: deps.now(),
        downloaded: false,
        // The page missed the start of a check it first sees past checking.
        partial: name !== 'CheckingForUpdate',
      };
      requested = undefined;
      seenCheck = true;
      lastCheckAtMs = running.startedAtMs;
    }
    if (!running) {
      // A check that ended before the page listened is the startup check.
      if (outcomeOf(name) !== undefined) seenCheck = true;
      return;
    }
    if (name === 'Downloading' || name === 'Unzipping')
      running.downloaded = true;
    const outcome = outcomeOf(name);
    if (outcome === undefined) return;
    deps.report({ ...running, outcome, endedAtMs: deps.now() });
    running = undefined;
  }

  return { tick, focus, observe };
}

/**
 * Checks for web bundle updates while the desktop app runs: every
 * `BUNDLE_CHECK_INTERVAL_MS`, and when the window comes to the front or the
 * computer wakes `BUNDLE_RETURN_CHECK_GAP_MS` or more after the last check.
 * A downloaded update still waits for the person (Update), the page being
 * hidden, or the next launch. Returns the status observer for the provider.
 */
export function useDesktopBundleUpdateChecks(
  status: () => BundleUpdateStatus,
  paused: () => boolean
): (status: BundleUpdateStatus) => void {
  const checks = createBundleUpdateChecks({
    now: Date.now,
    status,
    paused,
    online: () => navigator.onLine,
    startCheck: () => invoke('check_for_update'),
    report: reportBundleCheck,
  });
  const interval = setInterval(checks.tick, BUNDLE_CHECK_TICK_MS);
  const onVisibilityChange = () => {
    if (document.visibilityState === 'visible') checks.focus();
  };
  window.addEventListener('focus', checks.focus);
  document.addEventListener('visibilitychange', onVisibilityChange);
  onCleanup(() => {
    clearInterval(interval);
    window.removeEventListener('focus', checks.focus);
    document.removeEventListener('visibilitychange', onVisibilityChange);
  });
  return checks.observe;
}

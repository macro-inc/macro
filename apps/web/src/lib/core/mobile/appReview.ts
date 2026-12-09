import { analytics } from '@app/lib/analytics';
import { invoke } from '@app/lib/tauri/invoke';
import {
  enableIosAppReviewPrompt,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { isEditableInput } from '@core/util/isEditableInput';
import { isPlatform } from '@core/util/platform';
import { hasAutomaticReloadHolds } from '@core/util/reloadForNewerBuild';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';
import { z } from 'zod';
import { virtualKeyboardVisible } from './virtualKeyboard';

/** A finished action the user can feel good about. */
export type AppReviewTrigger =
  | 'task_completed'
  | 'channel_message_sent'
  | 'email_sent';

// Records outlive bundle updates: give a field added later a default, or
// every older record fails to parse and its install history restarts.
const appReviewStateSchema = z.object({
  firstSeenAt: z.number(),
  activeDays: z.number(),
  /** `Date.toDateString()` of the last day counted in `activeDays`. */
  lastActiveDay: z.string(),
  successCount: z.number(),
  requestCount: z.number(),
  lastRequestedAt: z.number().optional(),
});

/** What this install has done, kept across launches and bundle updates. */
export type AppReviewState = z.infer<typeof appReviewStateSchema>;

const STORAGE_KEY = 'macro-app-review';
const DAY_MS = 24 * 60 * 60 * 1000;
/** Measured from the first record this install stored, not the install. */
const MIN_FIRST_SEEN_AGE_MS = 7 * DAY_MS;
const MIN_ACTIVE_DAYS = 4;
const MIN_SUCCESSES = 3;
const COOL_DOWN_MS = 120 * DAY_MS;
/** Lets the success settle on screen before anything covers it. */
const REQUEST_DELAY_MS = 2000;
/**
 * A delay that ran this much long was spent suspended in the background, so
 * the success it followed is long gone from the screen.
 */
const STALE_DELAY_MS = 5000;

/** An install seen long and engaged enough to ask, and not asked recently. */
export function isEligibleForReview(state: AppReviewState, now: number) {
  if (now - state.firstSeenAt < MIN_FIRST_SEEN_AGE_MS) return false;
  if (state.activeDays < MIN_ACTIVE_DAYS) return false;
  if (state.successCount < MIN_SUCCESSES) return false;

  const lastRequestedAt = state.lastRequestedAt;
  if (lastRequestedAt !== undefined && now - lastRequestedAt < COOL_DOWN_MS)
    return false;

  return true;
}

/** Counts `now`'s calendar day as a day of use, once. */
export function withActiveDay(
  state: AppReviewState,
  now: number
): AppReviewState {
  const day = new Date(now).toDateString();
  if (state.lastActiveDay === day) return state;
  return { ...state, activeDays: state.activeDays + 1, lastActiveDay: day };
}

// Read fresh on every use rather than held in a signal: nothing renders this
// state, and the WebView can be reloaded between a success and its ask.
// Storage can be evicted or unreadable; starting over only delays an ask,
// because the first-seen age restarts with the record.
function readState(now: number): AppReviewState {
  let stored: unknown = null;
  try {
    stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null');
  } catch {
    // Unreadable storage or a corrupt record: start a fresh one.
  }

  const parsed = appReviewStateSchema.safeParse(stored);
  if (parsed.success) return parsed.data;
  return {
    firstSeenAt: now,
    activeDays: 0,
    lastActiveDay: '',
    successCount: 0,
    requestCount: 0,
  };
}

function writeState(state: AppReviewState) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Without storage the install never becomes eligible, which is safe.
  }
}

function recordActiveDay() {
  const now = Date.now();
  writeState(withActiveDay(readState(now), now));
}

/**
 * Counts days of use on iOS: the launch, and every return to the foreground,
 * since iOS can keep the app alive in the background for days. Counting runs
 * whatever the flag says, so a rollout reaches installs with history.
 */
export function startAppReviewTracking(): (() => void) | undefined {
  if (!isPlatform('ios')) return;

  // A push (a call, a notification) can launch the app without showing it.
  if (document.visibilityState === 'visible') recordActiveDay();
  const onVisibilityChange = () => {
    if (document.visibilityState === 'visible') recordActiveDay();
  };
  document.addEventListener('visibilitychange', onVisibilityChange);
  return () =>
    document.removeEventListener('visibilitychange', onVisibilityChange);
}

let requestScheduled = false;
// Holds the cool-down for the session should storing the ask have failed.
let requestedThisSession = false;
// An older binary lacks the plugin; stop asking it for the rest of the session.
let pluginMissing = false;

type Interruption = 'background' | 'typing' | 'overlay' | 'busy';

/** Why the prompt would interrupt the user right now, if it would. */
function interruption(): Interruption | undefined {
  if (document.visibilityState !== 'visible') return 'background';
  if (virtualKeyboardVisible() || isEditableInput(document.activeElement))
    return 'typing';

  const overlay = document.querySelector(
    '[role="dialog"], [role="alertdialog"], [role="menu"]'
  );
  if (overlay) return 'overlay';

  // Holds mark work a disruption would cut off: a call, an upload, an
  // import, a native sign-in sheet.
  if (hasAutomaticReloadHolds()) return 'busy';
  return undefined;
}

function recordRequest(trigger: AppReviewTrigger) {
  requestedThisSession = true;
  const now = Date.now();
  const state = readState(now);
  writeState({
    ...state,
    requestCount: state.requestCount + 1,
    lastRequestedAt: now,
  });
  analytics.track('app_review_requested', {
    trigger,
    daysSinceFirstSeen: Math.floor((now - state.firstSeenAt) / DAY_MS),
    activeDays: state.activeDays,
    successCount: state.successCount,
    priorRequests: state.requestCount,
  });
}

async function requestReview(trigger: AppReviewTrigger, scheduledAt: number) {
  await Telemetry.span('app_review.request', async (span) => {
    span.setAttr('trigger', trigger);

    if (Date.now() - scheduledAt > STALE_DELAY_MS) {
      span.setAttr('outcome', 'skipped_stale');
      return;
    }

    const reason = interruption();
    if (reason !== undefined) {
      span.setAttr('outcome', `skipped_${reason}`);
      return;
    }

    const result = await ResultAsync.fromPromise(
      invoke<{ requested: boolean }>('plugin:app-review|requestReview'),
      () => undefined
    );
    if (result.isErr()) {
      pluginMissing = true;
      span.setAttr('outcome', 'unavailable');
      return;
    }

    // The plugin asks only while a scene is in the foreground.
    if (!result.value.requested) {
      span.setAttr('outcome', 'not_foreground');
      return;
    }

    span.setAttr('outcome', 'requested');
    recordRequest(trigger);
  });
}

/**
 * Records a finished action and, when the install qualifies, asks for an App
 * Store rating a moment later, unless by then the user is typing, looking at
 * a dialog or menu, in a call or upload, or has left the app. A skipped ask
 * is dropped: the next success tries again. Call only after the server
 * accepted the action.
 */
export function noteAppReviewMoment(trigger: AppReviewTrigger) {
  if (!isPlatform('ios')) return;

  const now = Date.now();
  const stored = readState(now);
  // A save can finish after the user left the app; that is no day of use.
  const counted =
    document.visibilityState === 'visible'
      ? withActiveDay(stored, now)
      : stored;
  const state = { ...counted, successCount: counted.successCount + 1 };
  writeState(state);

  if (requestScheduled || requestedThisSession || pluginMissing) return;
  if (!isFeatureEnabled(enableIosAppReviewPrompt)) return;
  if (!isEligibleForReview(state, now)) return;

  // Keep the ask in the trace of the action that earned it when that trace
  // is still active. Callers past an await have none: the span then starts
  // its own trace, and `trigger` names the action.
  const parent = Telemetry.captureContext();
  requestScheduled = true;
  setTimeout(() => {
    fireAndForget(
      parent.run(() => requestReviewOnce(trigger, now)),
      'app-review'
    );
  }, REQUEST_DELAY_MS);
}

// Successes while an ask is pending neither schedule another nor ask twice.
async function requestReviewOnce(
  trigger: AppReviewTrigger,
  scheduledAt: number
) {
  try {
    await requestReview(trigger, scheduledAt);
  } finally {
    requestScheduled = false;
  }
}

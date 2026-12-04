import { analytics } from '@app/lib/analytics';
import { type Attributes, Telemetry } from '@macro-inc/observability';

/** The PostHog event every desktop web bundle check becomes. */
export const NATIVE_BUNDLE_CHECK_EVENT = 'native_bundle_check';

/**
 * What started a web bundle check in the desktop app. `startup` is the check
 * the native updater runs when it starts and after an applied update reloads
 * the page; `other` is one this page didn't schedule (Settings, or staging
 * before Restart to update).
 */
export type BundleCheckTrigger =
  | 'startup'
  | 'timer'
  | 'wake'
  | 'focus'
  | 'other';

/** How a web bundle check ended. */
export type BundleCheckOutcome =
  | 'up_to_date'
  | 'update_ready'
  | 'native_update_required'
  | 'clear_required'
  | 'waiting_for_wifi'
  | 'failed';

export type BundleCheck = {
  trigger: BundleCheckTrigger;
  outcome: BundleCheckOutcome;
  /** When the page saw the check start, in milliseconds since the epoch. */
  startedAtMs: number;
  endedAtMs: number;
  /** The check downloaded a bundle, rather than finding one saved earlier. */
  downloaded: boolean;
  /**
   * The page saw the check only after it started (the startup check runs
   * before the page listens), so its duration is too short.
   */
  partial: boolean;
};

export function bundleCheckAttributes(check: BundleCheck): Attributes {
  return {
    native_bundle_check_trigger: check.trigger,
    native_bundle_check_outcome: check.outcome,
    native_bundle_check_duration_ms: check.endedAtMs - check.startedAtMs,
    native_bundle_check_downloaded: check.downloaded,
    native_bundle_check_partial: check.partial,
  };
}

/**
 * Sends one desktop web bundle check to PostHog and as a span. The status
 * carries no error detail worth keeping, so a failure is reported by outcome
 * only.
 */
export function reportBundleCheck(check: BundleCheck) {
  const attributes = bundleCheckAttributes(check);
  analytics.track(NATIVE_BUNDLE_CHECK_EVENT, attributes);
  // Unclassed: a check that never runs or always fails must reach us for
  // every user, not a sample.
  const span = Telemetry.span('native.bundle.check', {
    startTime: check.startedAtMs,
    attributes,
  });
  if (check.outcome === 'failed') span.error('native bundle check failed');
  span.end(check.endedAtMs);
}

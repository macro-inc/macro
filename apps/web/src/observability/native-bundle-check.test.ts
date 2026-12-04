import { afterEach, expect, it, vi } from 'vitest';
import {
  type BundleCheck,
  NATIVE_BUNDLE_CHECK_EVENT,
  reportBundleCheck,
} from './native-bundle-check';

const telemetry = vi.hoisted(() => {
  const span = { end: vi.fn(), error: vi.fn() };
  return { track: vi.fn(), span: vi.fn(() => span), handle: span };
});
vi.mock('@app/lib/analytics', () => ({
  analytics: { track: telemetry.track },
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { span: telemetry.span },
}));

afterEach(() => vi.clearAllMocks());

function check(overrides: Partial<BundleCheck>): BundleCheck {
  return {
    trigger: 'focus',
    outcome: 'up_to_date',
    startedAtMs: 1_000,
    endedAtMs: 1_400,
    downloaded: false,
    partial: false,
    ...overrides,
  };
}

it('sends a check to PostHog and as a span timed by the page', () => {
  reportBundleCheck(check({ outcome: 'update_ready', downloaded: true }));
  const attributes = {
    native_bundle_check_trigger: 'focus',
    native_bundle_check_outcome: 'update_ready',
    native_bundle_check_duration_ms: 400,
    native_bundle_check_downloaded: true,
    native_bundle_check_partial: false,
  };
  expect(telemetry.track).toHaveBeenCalledWith(
    NATIVE_BUNDLE_CHECK_EVENT,
    attributes
  );
  expect(telemetry.span).toHaveBeenCalledWith('native.bundle.check', {
    startTime: 1_000,
    attributes,
  });
  expect(telemetry.handle.end).toHaveBeenCalledWith(1_400);
  expect(telemetry.handle.error).not.toHaveBeenCalled();
});

it('marks a failed check on its span', () => {
  reportBundleCheck(check({ outcome: 'failed' }));
  expect(telemetry.handle.error).toHaveBeenCalledWith(
    'native bundle check failed'
  );
});

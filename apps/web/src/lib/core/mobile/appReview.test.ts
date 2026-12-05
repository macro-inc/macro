import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppReviewState } from './appReview';

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  track: vi.fn(),
  platform: 'ios',
  flagOn: true,
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }));
vi.mock('@app/lib/analytics', () => ({ analytics: { track: mocks.track } }));
vi.mock('@core/util/platform', () => ({
  isPlatform: (target: string) => target === mocks.platform,
}));
vi.mock('@core/constant/featureFlags', () => ({
  enableIosAppReviewPrompt: { key: 'enable-ios-app-review-prompt' },
  isFeatureEnabled: () => mocks.flagOn,
}));
vi.mock('@core/util/reloadForNewerBuild', () => ({
  hasAutomaticReloadHolds: () => false,
}));

const DAY = 24 * 60 * 60 * 1000;
const NOW = new Date('2026-11-30T12:00:00').getTime();
const STORAGE_KEY = 'macro-app-review';

const ENGAGED: AppReviewState = {
  firstSeenAt: NOW - 10 * DAY,
  activeDays: 4,
  lastActiveDay: new Date(NOW).toDateString(),
  successCount: 2,
  requestCount: 0,
};

function stored(): AppReviewState {
  return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null');
}

// The module keeps per-session state, so each test loads a fresh copy.
async function load() {
  vi.resetModules();
  return await import('./appReview');
}

beforeEach(() => {
  vi.useFakeTimers({ now: NOW });
  localStorage.clear();
  document.body.innerHTML = '';
  mocks.invoke.mockReset();
  mocks.invoke.mockResolvedValue({ requested: true });
  mocks.track.mockReset();
  mocks.platform = 'ios';
  mocks.flagOn = true;
});

afterEach(() => {
  vi.useRealTimers();
});

describe('isEligibleForReview', () => {
  it('asks only an install old, active and successful enough', async () => {
    const { isEligibleForReview } = await load();

    expect(isEligibleForReview({ ...ENGAGED, successCount: 3 }, NOW)).toBe(
      true
    );
    expect(
      isEligibleForReview(
        { ...ENGAGED, successCount: 3, firstSeenAt: NOW - 6 * DAY },
        NOW
      )
    ).toBe(false);
    expect(
      isEligibleForReview({ ...ENGAGED, successCount: 3, activeDays: 3 }, NOW)
    ).toBe(false);
    expect(isEligibleForReview(ENGAGED, NOW)).toBe(false);
  });

  it('waits 120 days after the last ask', async () => {
    const { isEligibleForReview } = await load();
    const asked = { ...ENGAGED, successCount: 3, requestCount: 1 };

    expect(
      isEligibleForReview({ ...asked, lastRequestedAt: NOW - 119 * DAY }, NOW)
    ).toBe(false);
    expect(
      isEligibleForReview({ ...asked, lastRequestedAt: NOW - 120 * DAY }, NOW)
    ).toBe(true);
  });
});

it('counts each calendar day of use once', async () => {
  const { withActiveDay } = await load();
  const today = withActiveDay({ ...ENGAGED, lastActiveDay: '' }, NOW);

  expect(today.activeDays).toBe(5);
  expect(withActiveDay(today, NOW + 60_000).activeDays).toBe(5);
  expect(withActiveDay(today, NOW + DAY).activeDays).toBe(6);
});

it('asks after the delay on a qualifying success and records it', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  const { noteAppReviewMoment } = await load();

  noteAppReviewMoment('task_completed');
  expect(mocks.invoke).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith(
    'plugin:app-review|requestReview'
  );
  expect(mocks.track).toHaveBeenCalledExactlyOnceWith('app_review_requested', {
    trigger: 'task_completed',
    daysSinceFirstSeen: 10,
    activeDays: 4,
    successCount: 3,
    priorRequests: 0,
  });
  expect(stored()).toMatchObject({
    requestCount: 1,
    lastRequestedAt: NOW + 2000,
  });

  // The cool-down holds the next success back.
  noteAppReviewMoment('email_sent');
  await vi.advanceTimersByTimeAsync(2000);
  expect(mocks.invoke).toHaveBeenCalledOnce();
});

it('keeps the cool-down for the session when storing the ask fails', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  const { noteAppReviewMoment } = await load();
  const write = vi
    .spyOn(Storage.prototype, 'setItem')
    .mockImplementation(() => {
      throw new DOMException('full', 'QuotaExceededError');
    });

  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);
  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).toHaveBeenCalledOnce();
  write.mockRestore();
});

it('counts a success finished in the background, but not its day', async () => {
  localStorage.setItem(
    STORAGE_KEY,
    JSON.stringify({ ...ENGAGED, lastActiveDay: '' })
  );
  const { noteAppReviewMoment } = await load();
  const visibility = vi
    .spyOn(document, 'visibilityState', 'get')
    .mockReturnValue('hidden');

  noteAppReviewMoment('task_completed');

  expect(stored()).toMatchObject({ activeDays: 4, successCount: 3 });
  visibility.mockRestore();
});

it('drops the ask while the user is typing', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  const { noteAppReviewMoment } = await load();
  const composer = document.createElement('textarea');
  document.body.append(composer);

  noteAppReviewMoment('channel_message_sent');
  composer.focus();
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(stored()).toMatchObject({ successCount: 3, requestCount: 0 });
});

it('drops the ask while a dialog is open', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  const { noteAppReviewMoment } = await load();
  const dialog = document.createElement('div');
  dialog.setAttribute('role', 'dialog');
  document.body.append(dialog);

  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).not.toHaveBeenCalled();
});

it('drops an ask whose delay ran while the app was suspended', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  const { noteAppReviewMoment } = await load();

  noteAppReviewMoment('task_completed');
  // Timers stop while iOS suspends the app; the clock does not.
  vi.setSystemTime(NOW + 60 * 60 * 1000);
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).not.toHaveBeenCalled();
});

it('counts successes but never asks with the flag off', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  mocks.flagOn = false;
  const { noteAppReviewMoment } = await load();

  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(stored().successCount).toBe(3);
});

it('stops asking a binary without the plugin and records nothing', async () => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(ENGAGED));
  mocks.invoke.mockRejectedValue('Plugin app-review not found');
  const { noteAppReviewMoment } = await load();

  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);
  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).toHaveBeenCalledOnce();
  expect(mocks.track).not.toHaveBeenCalled();
  expect(stored()).toMatchObject({ successCount: 4, requestCount: 0 });
});

it('starts a fresh record on a first success, which is never eligible', async () => {
  const { noteAppReviewMoment } = await load();

  noteAppReviewMoment('task_completed');
  await vi.advanceTimersByTimeAsync(2000);

  expect(mocks.invoke).not.toHaveBeenCalled();
  expect(stored()).toMatchObject({
    firstSeenAt: NOW,
    activeDays: 1,
    successCount: 1,
  });
});

it('counts a day of use only when the app is on screen', async () => {
  const { startAppReviewTracking } = await load();
  const visibility = vi
    .spyOn(document, 'visibilityState', 'get')
    .mockReturnValue('hidden');

  const stop = startAppReviewTracking();
  expect(localStorage.getItem(STORAGE_KEY)).toBeNull();

  visibility.mockReturnValue('visible');
  document.dispatchEvent(new Event('visibilitychange'));
  expect(stored()).toMatchObject({ activeDays: 1 });

  stop?.();
  visibility.mockRestore();
});

it('does nothing outside the iOS app', async () => {
  mocks.platform = 'android';
  const { noteAppReviewMoment, startAppReviewTracking } = await load();

  expect(startAppReviewTracking()).toBeUndefined();
  noteAppReviewMoment('task_completed');

  expect(localStorage.getItem(STORAGE_KEY)).toBeNull();
});

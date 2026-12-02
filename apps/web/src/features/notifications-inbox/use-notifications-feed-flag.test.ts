import { beforeEach, expect, it, vi } from 'vitest';
import { useNotificationsFeedFlag } from './use-notifications-feed-flag';

const mocks = vi.hoisted(() => ({ enabled: true, touch: false }));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: mocks.enabled, loading: false }),
}));
vi.mock('@core/constant/featureFlags', () => ({ enableNotificationsFeed: {} }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));

beforeEach(() => {
  mocks.enabled = true;
  mocks.touch = false;
});

it('shows the feed on desktop when the flag is on', () => {
  expect(useNotificationsFeedFlag()()).toBe(true);
});

it('shows no feed on touch devices, even with the flag on', () => {
  mocks.touch = true;

  expect(useNotificationsFeedFlag()()).toBe(false);
});

it('shows no feed while the flag is off', () => {
  mocks.enabled = false;

  expect(useNotificationsFeedFlag()()).toBe(false);
});

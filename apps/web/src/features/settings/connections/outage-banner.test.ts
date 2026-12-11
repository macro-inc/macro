import { afterEach, describe, expect, it, vi } from 'vitest';

// PostHog's answer per flag key; a missing key is a flag PostHog doesn't know.
const posthogAnswers = vi.hoisted(() => new Map<string, boolean>());
vi.mock('@app/lib/analytics', () => ({
  analytics: {
    posthog: {
      __loaded: true,
      isFeatureEnabled: (key: string) => posthogAnswers.get(key),
      onFeatureFlags: () => () => {},
    },
  },
}));

async function loadFlags() {
  vi.resetModules();
  return import('@core/constant/featureFlags');
}

afterEach(() => {
  posthogAnswers.clear();
});

describe('pipedream outage banner gate', () => {
  it('stays off until PostHog turns it on, and goes off when PostHog does', async () => {
    const { isFeatureEnabled, pipedreamOutageBanner } = await loadFlags();

    expect(pipedreamOutageBanner).toEqual({ key: 'pipedream-outage-banner' });
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(false);

    posthogAnswers.set('pipedream-outage-banner', true);
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(true);

    posthogAnswers.set('pipedream-outage-banner', false);
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(false);
  });
});

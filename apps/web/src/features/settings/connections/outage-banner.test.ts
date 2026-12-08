import { afterEach, describe, expect, it, vi } from 'vitest';

// PostHog's answer per flag key; a missing key is a flag PostHog doesn't know.
const posthogAnswers = vi.hoisted(() => new Map<string, boolean>());
vi.mock('@app/lib/analytics', () => ({
  analytics: {
    posthog: {
      isFeatureEnabled: (key: string) => posthogAnswers.get(key),
    },
  },
}));

async function loadFlags() {
  vi.resetModules();
  return import('@core/constant/featureFlags');
}

afterEach(() => {
  posthogAnswers.clear();
  vi.unstubAllEnvs();
});

describe('pipedream outage banner gate', () => {
  it('stays off until PostHog turns it on, and goes off when PostHog does', async () => {
    vi.stubEnv('VITE_PIPEDREAM_OUTAGE_BANNER', '');
    const { isFeatureEnabled, pipedreamOutageBanner } = await loadFlags();

    // A default would override PostHog and remove the no-deploy kill switch.
    expect(pipedreamOutageBanner).toEqual({
      key: 'pipedream-outage-banner',
      override: undefined,
    });
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(false);

    posthogAnswers.set('pipedream-outage-banner', true);
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(true);

    posthogAnswers.set('pipedream-outage-banner', false);
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(false);
  });

  it('follows VITE_PIPEDREAM_OUTAGE_BANNER over PostHog when set', async () => {
    vi.stubEnv('VITE_PIPEDREAM_OUTAGE_BANNER', 'true');
    const { isFeatureEnabled, pipedreamOutageBanner } = await loadFlags();
    posthogAnswers.set('pipedream-outage-banner', false);
    expect(isFeatureEnabled(pipedreamOutageBanner)).toBe(true);
  });
});

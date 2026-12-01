/** @vitest-environment jsdom */
import { IMPORT_CATEGORIES } from '@app/features/connector-import/core/catalog';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import { afterAll, afterEach, beforeAll, expect, it, vi } from 'vitest';
import { ImportAction } from './import-action';

type FlagsListener = (
  flags: string[],
  variants: Record<string, unknown>,
  context: { errorsLoading?: boolean }
) => void;

// PostHog as the app's provider sees it: flags answer asynchronously, through
// the `onFeatureFlags` callback.
const posthog = vi.hoisted(() => {
  let listener: FlagsListener | undefined;
  let enabled: string[] = [];
  return {
    __loaded: true,
    featureFlags: { getFlags: () => [] },
    onFeatureFlags(callback: FlagsListener) {
      listener = callback;
      return () => {
        listener = undefined;
      };
    },
    getFeatureFlagResult: (key: string) => ({ enabled: enabled.includes(key) }),
    deliver(flags: string[]) {
      enabled = flags;
      listener?.(flags, {}, {});
    },
  };
});
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ posthog }),
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => true,
}));
vi.mock('@core/util/lazyNamed', () => ({ lazyNamed: () => () => null }));
vi.mock('@app/features/connector-import/connector-import-dialog', () => ({}));

const FLAG = 'enable-example-import';
const hubspot = IMPORT_CATEGORIES.crm.providers.find(
  (provider) => provider.appSlug === 'hubspot'
);

beforeAll(() => {
  if (hubspot) hubspot.flag = { key: FLAG, override: undefined };
});
afterAll(() => {
  if (hubspot) delete hubspot.flag;
});
afterEach(cleanup);

it('offers a flagged import once its flag arrives, and withdraws it when the flag goes off', async () => {
  render(() => (
    <PosthogProvider>
      <ImportAction appSlug="hubspot" name="HubSpot" />
    </PosthogProvider>
  ));
  const action = () =>
    screen.queryByRole('button', { name: 'Import from HubSpot' });
  expect(action()).toBeNull();

  posthog.deliver([FLAG]);
  await waitFor(() => expect(action()).not.toBeNull());

  posthog.deliver([]);
  await waitFor(() => expect(action()).toBeNull());
});

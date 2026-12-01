/** @vitest-environment jsdom */
import { IMPORT_CATEGORIES } from '@app/features/connector-import/core/catalog';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { Show } from 'solid-js';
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
// Stands in for the lazily loaded import dialog host.
vi.mock('@core/util/lazyNamed', () => ({
  lazyNamed: () => (props: { open: boolean }) => (
    <Show when={props.open}>
      <div role="dialog" aria-label="Import" />
    </Show>
  ),
}));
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

it('brings a withdrawn import back closed when its flag returns', async () => {
  render(() => (
    <PosthogProvider>
      <ImportAction appSlug="hubspot" name="HubSpot" />
    </PosthogProvider>
  ));
  posthog.deliver([FLAG]);
  fireEvent.click(
    await screen.findByRole('button', { name: 'Import from HubSpot' })
  );
  expect(await screen.findByRole('dialog', { name: 'Import' })).toBeTruthy();

  posthog.deliver([]);
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: 'Import' })).toBeNull()
  );
  posthog.deliver([FLAG]);
  await screen.findByRole('button', { name: 'Import from HubSpot' });
  expect(screen.queryByRole('dialog', { name: 'Import' })).toBeNull();
  posthog.deliver([]);
});

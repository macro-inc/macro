/** @vitest-environment jsdom */
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type { Connector } from '@service-cognition/generated/schemas';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { afterAll, afterEach, beforeAll, expect, it, vi } from 'vitest';
import { ConnectorImportPromotion } from './connector-import';
import { IMPORT_CATEGORIES } from './core/catalog';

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
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: { listConnectors: vi.fn() },
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@queries/prompt-dismissals', () => ({
  usePromptDismissalsQuery: () => ({
    isSuccess: true,
    isError: false,
    data: { dismissed: [] },
  }),
  dismissPromptEverywhere: vi.fn(),
}));
vi.mock('@app/features/chat/ChatWithAgentButton', () => ({
  openChatWithInput: vi.fn(),
}));

const FLAG = 'enable-example-import';
const hubspot = IMPORT_CATEGORIES.crm.providers.find(
  (provider) => provider.appSlug === 'hubspot'
);

/** HubSpot connected, with the server's say on whether it can import. */
const hubspotConnector = (importAvailable: boolean): Connector => ({
  key: 'app/hubspot',
  target: { type: 'app', slug: 'hubspot' },
  name: 'HubSpot',
  status: 'connected',
  connectable: true,
  mcp: true,
  api: false,
  importAvailable,
});

beforeAll(() => {
  if (hubspot) hubspot.flag = { key: FLAG, override: undefined };
});
afterAll(() => {
  if (hubspot) delete hubspot.flag;
});
afterEach(() => {
  cleanup();
  queryClient.clear();
  localStorage.clear();
});

it('reads the server again when a flag turns on under an open dialog, so its Import action shows', async () => {
  const client = vi.mocked(cognitionApiServiceClient);
  // The server refuses the import while the flag is off, and allows it after.
  client.listConnectors
    .mockResolvedValueOnce(ok([hubspotConnector(false)]))
    .mockResolvedValue(ok([hubspotConnector(true)]));
  render(() => (
    <QueryClientProvider client={queryClient}>
      <PosthogProvider>
        <ConnectorImportPromotion category="crm" applies />
      </PosthogProvider>
    </QueryClientProvider>
  ));
  fireEvent.click(screen.getByRole('button', { name: 'Import customers' }));
  // The dialog's code loads on first open.
  expect(
    await screen.findByRole(
      'button',
      { name: 'Connect Salesforce' },
      { timeout: 20_000 }
    )
  ).toBeTruthy();
  const importHubspot = () =>
    screen.queryByRole('button', { name: 'Import from HubSpot' });
  expect(importHubspot()).toBeNull();

  posthog.deliver([FLAG]);
  await waitFor(() => expect(importHubspot()).not.toBeNull(), {
    timeout: 5_000,
  });

  posthog.deliver([]);
  await waitFor(() => expect(importHubspot()).toBeNull(), { timeout: 5_000 });
}, 60_000);

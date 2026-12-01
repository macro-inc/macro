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
// The production client's timing (`@queries/client`): a read stays fresh for
// five minutes. Retries are off so a failed read fails at once.
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: {
        queries: {
          staleTime: 1000 * 60 * 5,
          gcTime: 1000 * 60 * 10,
          refetchOnWindowFocus: false,
          retry: false,
        },
      },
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

/** HubSpot connected, and the server says its connection can import. */
const HUBSPOT: Connector = {
  key: 'app/hubspot',
  target: { type: 'app', slug: 'hubspot' },
  name: 'HubSpot',
  status: 'connected',
  connectable: true,
  mcp: true,
  api: false,
  importAvailable: true,
};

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

function renderPromotion() {
  render(() => (
    <QueryClientProvider client={queryClient}>
      <PosthogProvider>
        <ConnectorImportPromotion category="crm" applies />
      </PosthogProvider>
    </QueryClientProvider>
  ));
}

const importHubspot = () =>
  screen.queryByRole('button', { name: 'Import from HubSpot' });
const hubspotRow = () => screen.queryByText('Companies, contacts and deals');
const settled = () => waitFor(() => expect(queryClient.isFetching()).toBe(0));

// The server's `importAvailable` does not depend on rollout flags, so a flag
// changes only which rows the catalog offers: the connectors list the dialog
// already read answers for a row the flag adds.
it('offers and withdraws a flagged provider from the list already read', async () => {
  const client = vi.mocked(cognitionApiServiceClient);
  client.listConnectors.mockReset().mockResolvedValue(ok([HUBSPOT]));
  renderPromotion();
  fireEvent.click(screen.getByRole('button', { name: 'Import customers' }));
  // The dialog's code loads on first open.
  await screen.findByRole(
    'button',
    { name: 'Connect Salesforce' },
    { timeout: 20_000 }
  );
  await settled();
  const reads = client.listConnectors.mock.calls.length;
  expect(hubspotRow()).toBeNull();

  posthog.deliver([FLAG]);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  await settled();
  expect(client.listConnectors).toHaveBeenCalledTimes(reads);

  posthog.deliver([]);
  await waitFor(() => expect(hubspotRow()).toBeNull());
  expect(importHubspot()).toBeNull();
  expect(client.listConnectors).toHaveBeenCalledTimes(reads);
}, 60_000);

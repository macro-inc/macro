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

/** A server answer the test lets through when it chooses. */
function held<T>() {
  let release!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

function renderPromotion() {
  render(() => (
    <QueryClientProvider client={queryClient}>
      <PosthogProvider>
        <ConnectorImportPromotion category="crm" applies />
      </PosthogProvider>
    </QueryClientProvider>
  ));
}

async function openDialog() {
  fireEvent.click(screen.getByRole('button', { name: 'Import customers' }));
  // The dialog's code loads on first open.
  await screen.findByRole(
    'button',
    { name: 'Connect Salesforce' },
    { timeout: 20_000 }
  );
}

const importHubspot = () =>
  screen.queryByRole('button', { name: 'Import from HubSpot' });

it('reads the server again when the flag turns on while the first read is still out', async () => {
  const client = vi.mocked(cognitionApiServiceClient);
  // The dialog's first read predates the flag, and answers only later.
  const first =
    held<
      Awaited<ReturnType<typeof cognitionApiServiceClient.listConnectors>>
    >();
  client.listConnectors
    .mockReset()
    .mockReturnValueOnce(first.promise)
    .mockResolvedValue(ok([hubspotConnector(true)]));
  renderPromotion();
  await openDialog();
  await waitFor(() => expect(client.listConnectors).toHaveBeenCalledTimes(1));

  posthog.deliver([FLAG]);
  await waitFor(() => expect(client.listConnectors).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(importHubspot()).not.toBeNull(), {
    timeout: 5_000,
  });
  // The read from before the flag answers last, and changes nothing.
  first.release(ok([hubspotConnector(false)]));
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(importHubspot()).not.toBeNull();
  posthog.deliver([]);
}, 60_000);

it('reads again for each time the flag comes back on', async () => {
  const client = vi.mocked(cognitionApiServiceClient);
  client.listConnectors
    .mockReset()
    .mockResolvedValueOnce(ok([hubspotConnector(false)]))
    .mockResolvedValue(ok([hubspotConnector(true)]));
  renderPromotion();
  await openDialog();
  await waitFor(() => expect(client.listConnectors).toHaveBeenCalledTimes(1));

  posthog.deliver([FLAG]);
  posthog.deliver([]);
  posthog.deliver([FLAG]);
  await waitFor(() => expect(importHubspot()).not.toBeNull(), {
    timeout: 5_000,
  });
  expect(client.listConnectors.mock.calls.length).toBeGreaterThanOrEqual(2);
  posthog.deliver([]);
}, 60_000);

it('reads nothing again for a flag that turns on after the dialog closed', async () => {
  const client = vi.mocked(cognitionApiServiceClient);
  client.listConnectors
    .mockReset()
    .mockResolvedValue(ok([hubspotConnector(false)]));
  renderPromotion();
  await openDialog();
  await waitFor(() => expect(client.listConnectors).toHaveBeenCalledTimes(1));
  fireEvent.keyDown(document.activeElement ?? document.body, {
    key: 'Escape',
  });
  await waitFor(() =>
    expect(
      screen.queryByRole('button', { name: 'Connect Salesforce' })
    ).toBeNull()
  );

  posthog.deliver([FLAG]);
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(client.listConnectors).toHaveBeenCalledTimes(1);
  posthog.deliver([]);
}, 60_000);

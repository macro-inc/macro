/** @vitest-environment jsdom */
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { queryClient } from '@queries/client';
import { readConnectors } from '@queries/connectors';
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

type ListResult = Awaited<
  ReturnType<typeof cognitionApiServiceClient.listConnectors>
>;

/** Server answers the test lets through when it chooses, one per read. */
function server() {
  const client = vi.mocked(cognitionApiServiceClient);
  const reads: {
    eligibility: boolean;
    release: (value: ListResult) => void;
  }[] = [];
  client.listConnectors.mockReset().mockImplementation(
    (options?: { signal?: AbortSignal }) =>
      new Promise<ListResult>((release) => {
        // The dialog's eligibility read carries its own abort signal; the
        // shared list's reads do not.
        reads.push({ eligibility: options?.signal !== undefined, release });
      })
  );
  return {
    eligibilityReads: () => reads.filter((read) => read.eligibility).length,
    /** Answer every read still out with HubSpot's eligibility. */
    answerAll(importAvailable: boolean) {
      for (const read of reads.splice(0)) {
        read.release(ok([hubspotConnector(importAvailable)]));
      }
    },
    /** Answer the newest eligibility read. */
    answerLatest(importAvailable: boolean) {
      const index = reads.findLastIndex((read) => read.eligibility);
      const [read] = reads.splice(index, 1);
      read?.release(ok([hubspotConnector(importAvailable)]));
    },
  };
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
const hubspotRow = () => screen.queryByText('Companies, contacts and deals');
/** The promotion card lists HubSpot once the flag has reached the catalog. */
const cardOffersHubspot = () =>
  document.querySelector('[aria-label*="HubSpot"]') !== null;
const settled = () => waitFor(() => expect(queryClient.isFetching()).toBe(0));

it('reads eligibility for the new providers while the first read is still out', async () => {
  const reads = server();
  renderPromotion();
  await openDialog();
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));

  posthog.deliver([FLAG]);
  await waitFor(() => expect(reads.eligibilityReads()).toBe(2));
  reads.answerLatest(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  // The reads from before the flag answer last, and change nothing.
  reads.answerAll(false);
  await settled();
  expect(importHubspot()).not.toBeNull();
  posthog.deliver([]);
}, 60_000);

it('reads eligibility again each time the flag comes back on', async () => {
  const reads = server();
  renderPromotion();
  await openDialog();
  reads.answerAll(false);
  await settled();

  posthog.deliver([FLAG]);
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  reads.answerAll(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  posthog.deliver([]);
  await waitFor(() => expect(hubspotRow()).toBeNull());
  // The providers without HubSpot are read again too; answer them first.
  reads.answerAll(false);
  await settled();
  posthog.deliver([FLAG]);
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  reads.answerAll(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  posthog.deliver([]);
}, 60_000);

it('reads eligibility for a flag that turned on while the dialog was closed, on reopening', async () => {
  const reads = server();
  renderPromotion();
  await openDialog();
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  fireEvent.keyDown(document.activeElement ?? document.body, {
    key: 'Escape',
  });
  await waitFor(() => expect(hubspotRow()).toBeNull());
  expect(
    screen.queryByRole('button', { name: 'Connect Salesforce' })
  ).toBeNull();

  // The flag turns on while closed: nothing is read until the dialog opens.
  posthog.deliver([FLAG]);
  await waitFor(() => expect(cardOffersHubspot()).toBe(true));
  expect(reads.eligibilityReads()).toBe(1);
  fireEvent.click(screen.getByRole('button', { name: 'Import customers' }));
  // The read from the first opening is still out; a new one starts anyway.
  await waitFor(() => expect(reads.eligibilityReads()).toBe(2));
  reads.answerLatest(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  reads.answerAll(false);
  await settled();
  expect(importHubspot()).not.toBeNull();
  posthog.deliver([]);
}, 60_000);

it('leaves the shared connectors read to its other readers', async () => {
  const reads = server();
  renderPromotion();
  await openDialog();
  // Another surface (Settings deciding whether GitHub is already held) reads
  // the shared list while the dialog's first read is out.
  const shared = readConnectors();

  posthog.deliver([FLAG]);
  await waitFor(() => expect(reads.eligibilityReads()).toBe(2));
  reads.answerAll(true);
  await expect(shared).resolves.toEqual([hubspotConnector(true)]);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  posthog.deliver([]);
}, 60_000);

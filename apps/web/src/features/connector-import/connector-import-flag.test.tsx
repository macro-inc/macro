/** @vitest-environment jsdom */
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { queryClient } from '@queries/client';
import { readConnectors } from '@queries/connectors';
import {
  dropConnector,
  invalidateConnectors,
} from '@queries/connectors/connectors';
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
import { err, ok } from 'neverthrow';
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
    /** Fail the newest eligibility read, as a server outage would. */
    failLatest() {
      const index = reads.findLastIndex((read) => read.eligibility);
      const [read] = reads.splice(index, 1);
      read?.release(err([{ code: 'SERVER_ERROR', message: 'down' }]));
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

it('reads eligibility again when the flag returns to providers it read before', async () => {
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
  reads.answerAll(false);
  await settled();

  // The same providers again, read moments ago: still read again, and the
  // earlier answer is not trusted meanwhile.
  posthog.deliver([FLAG]);
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  await waitFor(() => expect(hubspotRow()).not.toBeNull());
  expect(importHubspot()).toBeNull();
  reads.answerAll(false);
  await settled();
  expect(importHubspot()).toBeNull();
  posthog.deliver([]);
}, 60_000);

it('follows a connection removed while the dialog is open', async () => {
  const reads = server();
  renderPromotion();
  posthog.deliver([FLAG]);
  await waitFor(() => expect(cardOffersHubspot()).toBe(true));
  await openDialog();
  reads.answerAll(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());

  // What removing the connection does to the cached lists: the row goes at
  // once, and every list is read again.
  dropConnector('app/hubspot');
  const refreshed = invalidateConnectors();
  await waitFor(() => expect(importHubspot()).toBeNull());
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  const client = vi.mocked(cognitionApiServiceClient);
  client.listConnectors.mockImplementation(async () => ok([]));
  reads.answerAll(false);
  await refreshed;
  await settled();
  expect(importHubspot()).toBeNull();
  posthog.deliver([]);
}, 60_000);

it('keeps a verified answer through a failed background read', async () => {
  const reads = server();
  renderPromotion();
  posthog.deliver([FLAG]);
  await waitFor(() => expect(cardOffersHubspot()).toBe(true));
  await openDialog();
  reads.answerAll(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());

  const again = queryClient.invalidateQueries({
    queryKey: ['connectors', 'importEligibility'],
  });
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  reads.failLatest();
  await again;
  await settled();
  expect(importHubspot()).not.toBeNull();
  posthog.deliver([]);
}, 60_000);

it('offers a retry when the first eligibility read fails', async () => {
  const reads = server();
  renderPromotion();
  posthog.deliver([FLAG]);
  await waitFor(() => expect(cardOffersHubspot()).toBe(true));
  await openDialog();
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  reads.failLatest();
  fireEvent.click(await screen.findByRole('button', { name: 'Retry' }));
  await waitFor(() => expect(reads.eligibilityReads()).toBe(1));
  reads.answerAll(true);
  await waitFor(() => expect(importHubspot()).not.toBeNull());
  posthog.deliver([]);
}, 60_000);

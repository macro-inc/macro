import { queryClient } from '@queries/client';
import type { EmailRecipientScoreRow } from '@service-storage/email-recipient-scores';
import { cleanup, render } from '@solidjs/testing-library';
import { onlineManager, QueryClientProvider } from '@tanstack/solid-query';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { currentQueryAccount } from '../auth/account-scope';
import { authKeys } from '../auth/keys';
import { emailKeys } from '../email/keys';
import type { ContextChannel, PersonFacts } from './context-facts';
import { createContactContextSource } from './context-source';

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { staleTime: Infinity, retry: false } },
    }),
  };
});

const VIEWER = 'macro|viewer@example.com';
const PEER = 'macro|peer@example.com';
const DM_ID = '018f0000-0000-7000-8000-000000000001';

function directMessage(viewedAt: string | null): ContextChannel {
  return {
    id: DM_ID,
    name: 'Peer',
    channelType: 'direct_message',
    updatedAt: '2025-01-01T00:00:00.000Z',
    viewedAt,
    participants: [{ userId: VIEWER }, { userId: PEER }],
    botParticipants: [],
    latestMessage: { createdAt: '2025-01-01T00:00:00.000Z' },
  };
}

function mountSource(
  channels: Accessor<readonly ContextChannel[] | undefined>
) {
  let facts: Accessor<ReadonlyMap<string, PersonFacts> | undefined> = () =>
    undefined;
  const [account] = createSignal(currentQueryAccount());
  function Harness() {
    facts = createContactContextSource({
      account,
      channels,
      enabled: () => true,
    });
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <Harness />
    </QueryClientProvider>
  ));
  return () => facts();
}

beforeEach(() => {
  queryClient.clear();
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: VIEWER,
    authenticated: true,
  });
  queryClient.setQueryData(emailKeys.links(VIEWER).queryKey, { links: [] });
  queryClient.setQueryData(emailKeys.recipientScores(VIEWER).queryKey, []);
});
afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.restoreAllMocks();
});

it('publishes nothing until the directory is complete', () => {
  const [channels, setChannels] = createSignal<
    readonly ContextChannel[] | undefined
  >();
  const facts = mountSource(channels);
  expect(facts()).toBeUndefined();

  setChannels([directMessage('2026-01-03T00:00:00.000Z')]);
  expect(facts()?.get(PEER)?.directMessage?.timestampMs).toBe(
    Date.parse('2026-01-03T00:00:00.000Z')
  );
});

it('follows the directory as a DM is viewed', () => {
  const [channels, setChannels] = createSignal<readonly ContextChannel[]>([
    directMessage(null),
  ]);
  const facts = mountSource(channels);
  expect(facts()?.get(PEER)?.directMessage?.timestampMs).toBe(
    Date.parse('2025-01-01T00:00:00.000Z')
  );

  setChannels([directMessage('2026-01-04T00:00:00.000Z')]);
  expect(facts()?.get(PEER)?.directMessage?.timestampMs).toBe(
    Date.parse('2026-01-04T00:00:00.000Z')
  );
});

it("leaves the previous account's cached inboxes alone when its account changes", async () => {
  vi.useFakeTimers();
  try {
    const other = 'macro|other@example.com';
    const inbox = (macroId: string, address: string) => ({
      links: [
        {
          id: 'inbox',
          macro_id: macroId,
          email_address: address,
          is_primary: true,
        },
      ],
    });
    queryClient.setQueryData(
      emailKeys.links(VIEWER).queryKey,
      inbox(VIEWER, 'viewer@example.com')
    );
    queryClient.setQueryData(
      emailKeys.links(other).queryKey,
      inbox(other, 'other@example.com')
    );
    const [account, setAccount] = createSignal(currentQueryAccount());
    function Harness() {
      createContactContextSource({
        account,
        channels: () => [],
        enabled: () => true,
      });
      return null;
    }
    render(() => (
      <QueryClientProvider client={queryClient}>
        <Harness />
      </QueryClientProvider>
    ));
    await vi.advanceTimersByTimeAsync(0);
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: other,
      authenticated: true,
    });
    setAccount(currentQueryAccount());
    await vi.advanceTimersByTimeAsync(0);
    expect(queryClient.getQueryData(emailKeys.links(VIEWER).queryKey)).toEqual(
      inbox(VIEWER, 'viewer@example.com')
    );
  } finally {
    vi.useRealTimers();
  }
});

it('merges sent-mail recipient scores into person facts and discards them when inboxes change', async () => {
  const correspondent = 'macro|correspondent@example.com';
  const newcomer = 'macro|newcomer@example.com';
  const scoreFixture: EmailRecipientScoreRow[] = [
    {
      userId: correspondent,
      frecencyMs: 1_796_000_000_000,
      lastSentMs: 1_795_900_000_000,
    },
  ];
  const replacementFixture: EmailRecipientScoreRow[] = [
    {
      userId: newcomer,
      frecencyMs: 1_796_100_000_000,
      lastSentMs: 1_796_000_000_000,
    },
  ];
  // Scores land only through the query's own fetch. Holding it offline keeps
  // that fetch from answering, so the fixtures below decide what lands.
  vi.useFakeTimers();
  onlineManager.setOnline(false);
  try {
    queryClient.setQueryData(emailKeys.links(VIEWER).queryKey, {
      links: [
        {
          id: 'inbox-a',
          macro_id: VIEWER,
          email_address: 'viewer@example.com',
          is_primary: true,
          removing: false,
        },
      ],
    });
    queryClient.removeQueries({
      queryKey: emailKeys.recipientScores._def,
    });
    const [channels] = createSignal<readonly ContextChannel[]>([
      directMessage('2026-01-03T00:00:00.000Z'),
    ]);
    const facts = mountSource(channels);
    await vi.advanceTimersByTimeAsync(0);
    expect(
      queryClient.getQueryState(
        emailKeys.recipientScores(VIEWER, 'inbox-a').queryKey
      )?.fetchStatus
    ).toBe('paused');
    expect(facts()?.get(PEER)?.directMessage?.timestampMs).toBe(
      Date.parse('2026-01-03T00:00:00.000Z')
    );
    expect(facts()?.get(PEER)?.emailFrecencyMs).toBeUndefined();

    queryClient.setQueryData(
      emailKeys.recipientScores(VIEWER, 'inbox-a').queryKey,
      scoreFixture
    );
    await vi.advanceTimersByTimeAsync(0);
    expect(facts()?.get(correspondent)?.emailFrecencyMs).toBe(
      1_796_000_000_000
    );
    expect(facts()?.get(PEER)?.directMessage?.timestampMs).toBe(
      Date.parse('2026-01-03T00:00:00.000Z')
    );

    // Removing the last inbox immediately drops scores from derived PersonFacts.
    queryClient.setQueryData(emailKeys.links(VIEWER).queryKey, { links: [] });
    await vi.advanceTimersByTimeAsync(0);
    expect(facts()?.get(correspondent)?.emailFrecencyMs).toBeUndefined();

    // Connecting a replacement inbox does not reuse the removed inbox's scores.
    queryClient.setQueryData(emailKeys.links(VIEWER).queryKey, {
      links: [
        {
          id: 'inbox-b',
          macro_id: VIEWER,
          email_address: 'replacement@example.com',
          is_primary: true,
          removing: false,
        },
      ],
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(
      queryClient.getQueryState(
        emailKeys.recipientScores(VIEWER, 'inbox-b').queryKey
      )?.fetchStatus
    ).toBe('paused');
    expect(facts()?.get(correspondent)?.emailFrecencyMs).toBeUndefined();

    queryClient.setQueryData(
      emailKeys.recipientScores(VIEWER, 'inbox-b').queryKey,
      replacementFixture
    );
    await vi.advanceTimersByTimeAsync(0);
    expect(facts()?.get(newcomer)?.emailFrecencyMs).toBe(1_796_100_000_000);
    expect(facts()?.get(correspondent)?.emailFrecencyMs).toBeUndefined();
  } finally {
    cleanup();
    queryClient.clear();
    onlineManager.setOnline(true);
    vi.useRealTimers();
  }
});

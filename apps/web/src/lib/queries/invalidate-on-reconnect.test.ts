import { databaseViewKeys } from '@app/features/block-database/queries/keys';
import { scheduledActionKeys } from '@app/features/routines/queries/keys';
import { accessRequestKeys } from '@queries/access-requests/keys';
import {
  agentSessionChangesKeys,
  agentSessionKeys,
} from '@queries/agent-session/keys';
import { agentKeys } from '@queries/agents/keys';
import { botKeys } from '@queries/bots/keys';
import { calendarKeys } from '@queries/calendar/keys';
import { calendarTeamKeys } from '@queries/calendar/team-keys';
import { callKeys } from '@queries/call/keys';
import { channelKeys } from '@queries/channel/keys';
import { emailKeys } from '@queries/email/keys';
import { externalChatsKeys } from '@queries/external-chats/keys';
import { harnessKeys } from '@queries/harnesses/keys';
import { historyKeys } from '@queries/history/keys';
import { importKeys } from '@queries/import/keys';
import { previewKeys } from '@queries/preview/keys';
import { slackImportKeys } from '@queries/slack-import/keys';
import { soupKeys } from '@queries/soup/keys';
import { databasesKeys, entityKeys, formsKeys } from '@queries/storage/keys';
import { whatsappLinkedKeys } from '@queries/whatsapp-linked/keys';
import { type QueryClient, QueryObserver } from '@tanstack/solid-query';
import { afterEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  client: undefined as unknown as QueryClient,
  onReconnect: undefined as undefined | (() => void),
}));
vi.mock('./client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  mocks.client = new QueryClient();
  return { queryClient: mocks.client };
});
vi.mock('@service-connection/websocket', () => ({ ws: {} }));
vi.mock('@macro-inc/collaboration/websocket', () => ({
  createReconnectEffect: (_ws: unknown, callback: () => void) => {
    mocks.onReconnect = callback;
  },
}));

const {
  GATEWAY_FED_QUERY_ROOTS,
  useInvalidateQueriesOnReconnect,
  useRefreshActiveCallsOnReconnect,
} = await import('./invalidate-on-reconnect');

afterEach(() => mocks.client.clear());

const seed = (queryKey: readonly unknown[]) => {
  mocks.client.setQueryData(queryKey, { seeded: true });
  return () => mocks.client.getQueryState(queryKey)?.isInvalidated;
};

describe('gateway reconnect', () => {
  it('marks the gateway-fed queries stale and leaves the rest', async () => {
    useInvalidateQueriesOnReconnect();
    const allActiveCalls = seed(callKeys.allActive.queryKey);
    const requestState = seed(
      accessRequestKeys.entity('document', 'doc-1')._ctx.state(0).queryKey
    );
    const recentlyViewed = seed([...soupKeys.recentlyViewed._def, 'x']);
    const chat = seed(['chat', 'chat-1']);
    const unrelated = [
      seed(['properties', 'catalog']),
      seed(['contacts', 'all']),
      seed(['team', 'members']),
      // The Open handler and tracked-entity replay read these again.
      seed(['messages', 'channel-1']),
      seed(['bot-owner-profiles', 'bot-1']),
      seed(['systemStatus', 'current']),
    ];

    mocks.onReconnect?.();

    await vi.waitFor(() => expect(allActiveCalls()).toBe(true));
    expect(requestState()).toBe(true);
    expect(recentlyViewed()).toBe(true);
    expect(chat()).toBe(true);
    expect(unrelated.map((invalidated) => invalidated())).toEqual(
      unrelated.map(() => false)
    );
  });

  it('on web and desktop reads only the active calls again', async () => {
    useRefreshActiveCallsOnReconnect();
    const allActiveCalls = seed(callKeys.allActive.queryKey);
    const others = [
      seed(callKeys.active('channel-1').queryKey),
      seed(['chat', 'chat-1']),
      seed([...soupKeys.recentlyViewed._def, 'x']),
    ];

    mocks.onReconnect?.();

    await vi.waitFor(() => expect(allActiveCalls()).toBe(true));
    expect(others.map((invalidated) => invalidated())).toEqual(
      others.map(() => false)
    );
  });

  it.each([
    ['web and desktop', useRefreshActiveCallsOnReconnect],
    ['native mobile', useInvalidateQueriesOnReconnect],
  ])(
    'on %s drops an active-calls read started during the outage and reads again',
    async (_platform, mount) => {
      mount();
      const queryKey = callKeys.allActive.queryKey;
      const answers: Array<(value: string[]) => void> = [];
      const observer = new QueryObserver(mocks.client, {
        queryKey,
        queryFn: ({ signal }) =>
          new Promise<string[]>((resolve, reject) => {
            answers.push(resolve);
            signal.addEventListener('abort', () => reject(signal.reason));
          }),
        retry: false,
      });
      const unsubscribe = observer.subscribe(() => {});
      await vi.waitFor(() => expect(answers).toHaveLength(1));

      mocks.onReconnect?.();
      await vi.waitFor(() => expect(answers).toHaveLength(2));
      // The answer from before the reconnect never lands.
      answers[0]?.(['call-that-ended']);
      answers[1]?.(['call-still-live']);
      await vi.waitFor(() =>
        expect(mocks.client.getQueryData(queryKey)).toEqual(['call-still-live'])
      );
      unsubscribe();
    }
  );

  it('names only real query-key roots', () => {
    const factories = [
      accessRequestKeys,
      agentSessionChangesKeys,
      agentSessionKeys,
      agentKeys,
      botKeys,
      calendarKeys,
      calendarTeamKeys,
      callKeys,
      channelKeys,
      databaseViewKeys,
      databasesKeys,
      emailKeys,
      entityKeys,
      externalChatsKeys,
      formsKeys,
      harnessKeys,
      historyKeys,
      importKeys,
      previewKeys,
      scheduledActionKeys,
      slackImportKeys,
      soupKeys,
      whatsappLinkedKeys,
    ];
    // `chat` is keyed inline in `chatQueryOptions`.
    expect(new Set(GATEWAY_FED_QUERY_ROOTS)).toEqual(
      new Set([...factories.map((keys) => keys._def[0]), 'chat'])
    );
  });
});

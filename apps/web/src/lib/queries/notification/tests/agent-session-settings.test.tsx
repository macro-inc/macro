import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { err, ok, type Result } from 'neverthrow';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { queryClient } from '../../client';
import {
  useAgentSessionNotificationSettingsMutation,
  useAgentSessionNotificationSettingsWrites,
} from '../agent-session-settings';
import { notificationKeys } from '../keys';

const client = vi.hoisted(() => ({
  updateAgentSessionNotificationSettings: vi.fn(),
}));
vi.mock('@service-notification/client', () => ({
  notificationServiceClient: client,
}));
vi.mock('../../client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { mutations: { retry: false } },
    }),
  };
});

const key = notificationKeys.agentSessionSettings.queryKey;
const NOTHING = { sessionId: 's1', enabled: [] };
const WHEN_NEEDED = {
  sessionId: 's1',
  enabled: ['agent_session_waiting_for_input' as const, 'ping' as const],
};

/** What the client resolves with: the saved settings, or its errors. */
type Answer = Result<unknown, unknown>;

/** A server whose answers the test hands out, one write at a time. */
function heldServer() {
  const pending: ((answer: Answer) => void)[] = [];
  client.updateAgentSessionNotificationSettings.mockImplementation(
    () => new Promise<Answer>((resolve) => pending.push(resolve))
  );
  return {
    sent: () => client.updateAgentSessionNotificationSettings.mock.calls.length,
    answer: (answer: Answer) => pending.shift()?.(answer),
  };
}

/** Two menus, each with its own mutation, as remounted menus have. */
function setup() {
  let first!: ReturnType<typeof useAgentSessionNotificationSettingsMutation>;
  let second!: ReturnType<typeof useAgentSessionNotificationSettingsMutation>;
  let writes!: ReturnType<typeof useAgentSessionNotificationSettingsWrites>;
  function Test() {
    first = useAgentSessionNotificationSettingsMutation();
    second = useAgentSessionNotificationSettingsMutation();
    writes = useAgentSessionNotificationSettingsWrites();
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <Test />
    </QueryClientProvider>
  ));
  queryClient.setQueryData(key, []);
  return { first, second, writes };
}

const cached = () => queryClient.getQueryData(key);

afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.clearAllMocks();
});

describe('agent session settings writes', () => {
  it('sends overlapping choices in order and keeps the later one', async () => {
    const server = heldServer();
    const { first, second, writes } = setup();

    const nothing = first.mutateAsync(NOTHING);
    const whenNeeded = second.mutateAsync(WHEN_NEEDED);
    await waitFor(() => expect(server.sent()).toBe(1));
    // Every menu sees a write on its way, not just the one that started it.
    expect(writes()).toBe(2);
    expect(cached()).toEqual([WHEN_NEEDED]);

    // The earlier answer doesn't replace the later choice, and the later
    // write only goes out once the earlier one has landed.
    server.answer(ok(NOTHING));
    await nothing;
    expect(cached()).toEqual([WHEN_NEEDED]);
    await waitFor(() => expect(server.sent()).toBe(2));
    expect(
      client.updateAgentSessionNotificationSettings.mock.calls.map(
        ([, change]) => change
      )
    ).toEqual([{ enabled: [] }, { enabled: WHEN_NEEDED.enabled }]);

    server.answer(ok(WHEN_NEEDED));
    await whenNeeded;
    expect(cached()).toEqual([WHEN_NEEDED]);
    expect(writes()).toBe(0);
  });

  it('keeps a later choice when an earlier write fails', async () => {
    const server = heldServer();
    const { first, second } = setup();

    const nothing = first.mutateAsync(NOTHING);
    const whenNeeded = second.mutateAsync(WHEN_NEEDED);
    await waitFor(() => expect(server.sent()).toBe(1));
    server.answer(err([{ code: 'HTTP_ERROR', message: 'failed' }]));
    await expect(nothing).rejects.toBeDefined();
    expect(cached()).toEqual([WHEN_NEEDED]);

    await waitFor(() => expect(server.sent()).toBe(2));
    server.answer(ok(WHEN_NEEDED));
    await whenNeeded;
    expect(cached()).toEqual([WHEN_NEEDED]);
  });

  it('rolls a lone failed write back', async () => {
    const server = heldServer();
    const { first } = setup();
    queryClient.setQueryData(key, [WHEN_NEEDED]);

    const nothing = first.mutateAsync(NOTHING);
    await waitFor(() => expect(server.sent()).toBe(1));
    expect(cached()).toEqual([NOTHING]);
    server.answer(err([{ code: 'HTTP_ERROR', message: 'failed' }]));
    await expect(nothing).rejects.toBeDefined();
    expect(cached()).toEqual([WHEN_NEEDED]);
  });

  it('drops a session that is back to everything', async () => {
    const server = heldServer();
    const { first } = setup();
    queryClient.setQueryData(key, [WHEN_NEEDED]);
    const everything = {
      sessionId: 's1',
      enabled: [
        'agent_session_settled' as const,
        'agent_session_waiting_for_input' as const,
        'ping' as const,
      ],
    };

    const write = first.mutateAsync(everything);
    await waitFor(() => expect(server.sent()).toBe(1));
    expect(cached()).toEqual([]);
    server.answer(ok(everything));
    await write;
    expect(cached()).toEqual([]);
  });
});

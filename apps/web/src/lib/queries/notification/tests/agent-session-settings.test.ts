import { err, ok, type Result } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { queryClient } from '../../client';
// The email queries' harness mounts any query hooks under a real provider.
import { mountEmailMutation as mountQueryHooks } from '../../email/tests/mutation';
import {
  useAgentSessionNotificationSettingsMutation,
  useAgentSessionNotificationSettingsQuery,
  useAgentSessionNotificationSettingsWrites,
} from '../agent-session-settings';
import { notificationKeys } from '../keys';

const client = vi.hoisted(() => ({
  listAgentSessionNotificationSettings: vi.fn(),
  updateAgentSessionNotificationSettings: vi.fn(),
}));
vi.mock('@service-notification/client', () => ({
  notificationServiceClient: client,
}));
vi.mock('../../client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: {
        queries: { retry: false },
        mutations: { retry: false },
      },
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
  const hooks = mountQueryHooks(
    () => ({
      first: useAgentSessionNotificationSettingsMutation(),
      second: useAgentSessionNotificationSettingsMutation(),
      writes: useAgentSessionNotificationSettingsWrites(),
    }),
    queryClient
  );
  queryClient.setQueryData(key, []);
  return hooks;
}

const cached = () => queryClient.getQueryData(key);

/** What the server lists, until a test says otherwise. */
let stored: unknown[] = [];

beforeEach(() => {
  stored = [];
  client.listAgentSessionNotificationSettings.mockImplementation(async () =>
    ok({ sessions: stored })
  );
});

afterEach(() => {
  vi.clearAllMocks();
});

describe('agent session settings writes', () => {
  it('sends overlapping choices in order and keeps the later one', async () => {
    const server = heldServer();
    const { first, second, writes } = setup();

    const nothing = first.mutateAsync(NOTHING);
    const whenNeeded = second.mutateAsync(WHEN_NEEDED);
    await vi.waitFor(() => expect(server.sent()).toBe(1));
    // Every menu sees a write on its way, not just the one that started it.
    expect(writes()).toBe(2);
    expect(cached()).toEqual([WHEN_NEEDED]);

    // The earlier answer doesn't replace the later choice, and the later
    // write only goes out once the earlier one has landed.
    server.answer(ok(NOTHING));
    await nothing;
    expect(cached()).toEqual([WHEN_NEEDED]);
    await vi.waitFor(() => expect(server.sent()).toBe(2));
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
    await vi.waitFor(() => expect(server.sent()).toBe(1));
    server.answer(err([{ code: 'HTTP_ERROR', message: 'failed' }]));
    await expect(nothing).rejects.toBeDefined();
    expect(cached()).toEqual([WHEN_NEEDED]);

    await vi.waitFor(() => expect(server.sent()).toBe(2));
    server.answer(ok(WHEN_NEEDED));
    await whenNeeded;
    expect(cached()).toEqual([WHEN_NEEDED]);
  });

  it('rolls a lone failed write back', async () => {
    const server = heldServer();
    const { first } = setup();
    queryClient.setQueryData(key, [WHEN_NEEDED]);

    const nothing = first.mutateAsync(NOTHING);
    await vi.waitFor(() => expect(server.sent()).toBe(1));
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
    await vi.waitFor(() => expect(server.sent()).toBe(1));
    expect(cached()).toEqual([]);
    server.answer(ok(everything));
    await write;
    expect(cached()).toEqual([]);
  });
  it('restores the server’s settings when overlapping writes all fail', async () => {
    const server = heldServer();
    const { first, second } = setup();
    queryClient.setQueryData(key, [WHEN_NEEDED]);
    const failed = err([{ code: 'HTTP_ERROR', message: 'failed' }]);

    const nothing = first.mutateAsync(NOTHING);
    const everything = second.mutateAsync({
      sessionId: 's1',
      enabled: ['agent_session_settled'],
    });
    await vi.waitFor(() => expect(server.sent()).toBe(1));
    server.answer(failed);
    await expect(nothing).rejects.toBeDefined();
    await vi.waitFor(() => expect(server.sent()).toBe(2));
    server.answer(failed);
    await expect(everything).rejects.toBeDefined();

    expect(cached()).toEqual([WHEN_NEEDED]);
  });

  it('keeps an earlier saved choice when a later write fails', async () => {
    const server = heldServer();
    const { first, second } = setup();
    queryClient.setQueryData(key, [WHEN_NEEDED]);

    const nothing = first.mutateAsync(NOTHING);
    const settled = second.mutateAsync({
      sessionId: 's1',
      enabled: ['agent_session_settled'],
    });
    await vi.waitFor(() => expect(server.sent()).toBe(1));
    server.answer(ok(NOTHING));
    await nothing;
    await vi.waitFor(() => expect(server.sent()).toBe(2));
    server.answer(err([{ code: 'HTTP_ERROR', message: 'failed' }]));
    await expect(settled).rejects.toBeDefined();

    expect(cached()).toEqual([NOTHING]);
  });

  it('keeps a pending choice when a read lands during the write', async () => {
    const server = heldServer();
    stored = [WHEN_NEEDED];
    const { write, query } = mountQueryHooks(
      () => ({
        write: useAgentSessionNotificationSettingsMutation(),
        query: useAgentSessionNotificationSettingsQuery(() => true),
      }),
      queryClient
    );
    await vi.waitFor(() => expect(query.data).toEqual([WHEN_NEEDED]));

    const nothing = write.mutateAsync(NOTHING);
    await vi.waitFor(() => expect(server.sent()).toBe(1));
    // A focus or a newly opened menu reads while the server still holds
    // the old settings.
    await queryClient.refetchQueries({ queryKey: key });
    expect(cached()).toEqual([NOTHING]);

    stored = [NOTHING];
    server.answer(ok(NOTHING));
    await nothing;
    await vi.waitFor(() =>
      expect(client.listAgentSessionNotificationSettings).toHaveBeenCalledTimes(
        3
      )
    );
    expect(cached()).toEqual([NOTHING]);
  });
});

import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { queryClient } from '../../../lib/queries/client';
import { createAgentSessionNotificationSettings } from './create-agent-session-notification-settings';

const auth = vi.hoisted(() => ({ authenticated: true as boolean | undefined }));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true, loading: false }),
}));
vi.mock('@core/context/user', () => ({
  useIsAuthenticated: () => () => auth.authenticated,
}));
const client = vi.hoisted(() => ({
  listAgentSessionNotificationSettings: vi.fn(),
  updateAgentSessionNotificationSettings: vi.fn(),
}));
vi.mock('@service-notification/client', () => ({
  notificationServiceClient: client,
}));
vi.mock('../../../lib/queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: {
        mutations: { retry: false },
        queries: { retry: false },
      },
    }),
  };
});

type Settings = ReturnType<typeof createAgentSessionNotificationSettings>;

function mount(
  ...options: Parameters<typeof createAgentSessionNotificationSettings>[]
) {
  const menus: Settings[] = [];
  function Test() {
    for (const option of options) {
      menus.push(createAgentSessionNotificationSettings(...option));
    }
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <Test />
    </QueryClientProvider>
  ));
  return menus;
}

beforeEach(() => {
  auth.authenticated = true;
  client.listAgentSessionNotificationSettings.mockResolvedValue(
    ok({ sessions: [] })
  );
});
afterEach(() => {
  cleanup();
  queryClient.clear();
  vi.clearAllMocks();
});

describe('createAgentSessionNotificationSettings', () => {
  it('loads nothing for a signed-out visitor and offers no settings', async () => {
    auth.authenticated = false;
    const [settings] = mount([]);
    await Promise.resolve();

    expect(settings!.enabled()).toBe(false);
    expect(client.listAgentSessionNotificationSettings).not.toHaveBeenCalled();
  });

  it('loads only once the menu is for an agent session', async () => {
    const [isSession, setIsSession] = createSignal(false);
    const [settings] = mount([{ active: isSession }]);
    await Promise.resolve();
    expect(client.listAgentSessionNotificationSettings).not.toHaveBeenCalled();
    expect(settings!.loaded()).toBe(false);

    setIsSession(true);
    await waitFor(() => expect(settings!.loaded()).toBe(true));
    expect(client.listAgentSessionNotificationSettings).toHaveBeenCalledTimes(
      1
    );
  });

  it('holds every menu while any one of them is saving', async () => {
    let answer!: (value: unknown) => void;
    client.updateAgentSessionNotificationSettings.mockImplementation(
      () => new Promise((resolve) => (answer = resolve))
    );
    const [first, second] = mount([], []);
    await waitFor(() => expect(first!.loaded()).toBe(true));

    const saved = first!.setSessionPreset('s1', 'nothing');
    await waitFor(() => expect(second!.pending()).toBe(true));
    expect(first!.pending()).toBe(true);

    await waitFor(() =>
      expect(client.updateAgentSessionNotificationSettings).toHaveBeenCalled()
    );
    answer(ok({ sessionId: 's1', enabled: [] }));
    expect(await saved).toBe(true);
    await waitFor(() => expect(second!.pending()).toBe(false));
  });
});

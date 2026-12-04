const mocks = vi.hoisted(() => ({
  writeText: vi.fn<(text: string) => Promise<void>>(),
  success: vi.fn(),
  failure: vi.fn(),
}));

vi.mock('@app/features/calendar-view/copy-event-mention', () => ({
  copyCalendarEventMentionTarget: vi.fn(),
}));
vi.mock('@components/app/split-layout/componentRegistry', () => ({
  resolveComponent: vi.fn(() => ({ type: 'mock-component' })),
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.success, failure: mocks.failure },
}));
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.com',
}));
vi.mock('@notifications', () => ({
  getChannelNotificationParams: () => ({}),
}));

import {
  createRoutesManifest,
  decodePane,
  type SplitRoutes,
} from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  emailSplitRoute,
  emailThreadRoute,
  legacyContentRoute,
  notFoundRoute,
} from '@app/routes/routes';
import type { UnifiedNotification } from '@notifications';
import { beforeEach, expect, it, vi } from 'vitest';
import {
  copyNotificationLink,
  hasNotificationLink,
} from './notification-copy-link';

const routes = createRoutesManifest({
  definitions: [
    {
      ...appRoute,
      children: [
        { ...emailSplitRoute, children: [emailThreadRoute] },
        legacyContentRoute,
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => paneRoute({ id: emailSplitRoute.id, params: {} }),
} satisfies SplitRoutes);

const openedRoute = (link: string) => {
  const [root, ...segments] = new URL(link).pathname.split('/').filter(Boolean);
  expect(root).toBe('app');
  const leaf = decodePane(routes, segments)?.matches.at(-1);
  return leaf && { id: leaf.id, params: leaf.params };
};

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal('navigator', { clipboard: { writeText: mocks.writeText } });
});

it('copies a link that opens the reminded email thread', async () => {
  const notification = {
    entity_id: 'thread-1',
    entity_type: 'email_thread',
    notification_metadata: {
      tag: 'reminder',
      content: {
        description: 'Review copied links',
        reminderId: 'reminder-1',
      },
    },
  } as UnifiedNotification;

  mocks.writeText.mockResolvedValue(undefined);
  expect(await copyNotificationLink(notification)).toBe(true);

  expect(mocks.writeText).toHaveBeenCalledOnce();
  expect(openedRoute(mocks.writeText.mock.calls[0]![0])).toEqual({
    id: emailThreadRoute.id,
    params: { threadId: 'thread-1' },
  });
  // The context menu closes on copy; only a failure toasts.
  expect(mocks.success).not.toHaveBeenCalled();
});

it('reports a clipboard that refuses the link', async () => {
  mocks.writeText.mockRejectedValue(new Error('denied'));
  const notification = {
    entity_id: 'thread-1',
    entity_type: 'email_thread',
    notification_metadata: {
      tag: 'reminder',
      content: { description: 'Review', reminderId: 'reminder-1' },
    },
  } as UnifiedNotification;

  expect(await copyNotificationLink(notification)).toBe(false);
  expect(mocks.failure).toHaveBeenCalledWith('Could not copy link');
});

it('does not expose a legacy generic reminder URL', async () => {
  const notification = {
    entity_id: 'reminder-1',
    entity_type: 'reminder',
    notification_metadata: {
      tag: 'reminder',
      content: {
        description: 'Review copied links',
        reminderId: 'reminder-1',
      },
    },
  } as UnifiedNotification;

  expect(hasNotificationLink(notification)).toBe(false);
  expect(await copyNotificationLink(notification)).toBe(false);

  expect(mocks.writeText).not.toHaveBeenCalled();
  expect(mocks.success).not.toHaveBeenCalled();
});

it('has a link for a reminded email thread and a calendar event', () => {
  const emailReminder = {
    entity_id: 'thread-1',
    entity_type: 'email_thread',
    notification_metadata: {
      tag: 'reminder',
      content: { description: 'Review', reminderId: 'reminder-1' },
    },
  } as UnifiedNotification;
  const eventReminder = {
    entity_id: 'event-1',
    entity_type: 'calendar_event',
    notification_metadata: {
      tag: 'calendar_event_reminder',
      content: { eventId: 'event-1', title: 'Standup' },
    },
  } as UnifiedNotification;

  expect(hasNotificationLink(emailReminder)).toBe(true);
  expect(hasNotificationLink(eventReminder)).toBe(true);
});

it('has no link for a runtime or a team, which have no page', async () => {
  const runtimeRemoved = {
    entity_id: 'runtime-1',
    entity_type: 'harness',
    notification_metadata: {
      tag: 'runtime_access_removed',
      content: {
        runtimeName: 'Render box',
        agents: [{ botId: 'bot-1', name: 'Scout' }],
      },
    },
  } as UnifiedNotification;
  const emailSharingChanged = {
    entity_id: 'team-1',
    entity_type: 'team',
    notification_metadata: {
      tag: 'crm_email_sharing_changed',
      content: { teamId: 'team-1', reason: 'companies_merged' },
    },
  } as UnifiedNotification;

  expect(hasNotificationLink(runtimeRemoved)).toBe(false);
  expect(hasNotificationLink(emailSharingChanged)).toBe(false);
  expect(await copyNotificationLink(runtimeRemoved)).toBe(false);
  expect(mocks.writeText).not.toHaveBeenCalled();
});

it('links a password request to Passwords', async () => {
  const request = {
    entity_id: 'team-1',
    entity_type: 'team',
    notification_metadata: {
      tag: 'password_access_requested',
      content: {
        requestId: 'request-1',
        teamId: 'team-1',
        itemId: 'item-1',
        itemName: 'Shared login',
      },
    },
  } as UnifiedNotification;

  mocks.writeText.mockResolvedValue(undefined);
  expect(hasNotificationLink(request)).toBe(true);
  expect(await copyNotificationLink(request)).toBe(true);
  expect(mocks.writeText).toHaveBeenCalledWith(
    'https://macro.com/app/passwords'
  );
});

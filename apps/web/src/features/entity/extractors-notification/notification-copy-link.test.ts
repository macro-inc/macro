const mocks = vi.hoisted(() => ({
  writeText: vi.fn<(text: string) => Promise<void>>(),
  writeClipboardData:
    vi.fn<(data: Record<string, string | undefined>) => Promise<boolean>>(),
  success: vi.fn(),
  failure: vi.fn(),
  channelParams: vi.fn<() => { params?: Record<string, string> }>(() => ({})),
}));

vi.mock('@core/util/dataTransfer', () => ({
  writeClipboardData: mocks.writeClipboardData,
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
  getChannelNotificationParams: mocks.channelParams,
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
  settingsRoute,
} from '@app/routes/routes';
import type { EntityData } from '@entity/types/entity';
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
        settingsRoute,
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
  mocks.channelParams.mockReturnValue({});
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

const copied = () => mocks.writeText.mock.calls[0]![0];

const commentMention = (
  fileType?: string,
  subType?: 'task' | 'initiative_description'
) =>
  ({
    entity_id: 'doc-1',
    entity_type: 'document',
    notification_metadata: {
      tag: 'mentioned_in_document_comment',
      content: {
        commentId: 1,
        threadId: 1,
        documentName: 'Plan',
        mentionId: 'mention-1',
        owner: 'macro|owner@example.com',
        text: 'Have a look',
        fileType,
        subType: subType && { type: subType },
      },
    },
  }) as UnifiedNotification;

it.each([
  ['a markdown document', { fileType: 'md' }, 'md'],
  ['a task', { fileType: 'md', subType: { type: 'task' } }, 'task'],
  ['a PDF', { fileType: 'pdf' }, 'pdf'],
])(
  "copies Home's link for %s, which opens it",
  async (_kind, document, type) => {
    const entity = {
      type: 'document',
      id: 'doc-1',
      name: 'Plan',
      ...document,
    } as EntityData;

    mocks.writeText.mockResolvedValue(undefined);
    expect(await copyNotificationLink(commentMention(), entity)).toBe(true);

    expect(openedRoute(copied())).toEqual({
      id: legacyContentRoute.id,
      params: { type, id: 'doc-1' },
    });
  }
);

it("copies Home's link for an email thread, which opens it", async () => {
  const notification = {
    entity_id: 'thread-1',
    entity_type: 'email_thread',
    notification_metadata: {
      tag: 'new_email',
      content: {
        subject: 'Hi',
        snippet: 'Hello',
        threadId: 'thread-1',
        toEmail: 'reader@example.com',
      },
    },
  } as UnifiedNotification;
  const entity = { type: 'email', id: 'thread-1', name: 'Hi' } as EntityData;

  mocks.writeText.mockResolvedValue(undefined);
  expect(await copyNotificationLink(notification, entity)).toBe(true);

  expect(openedRoute(copied())).toEqual({
    id: emailThreadRoute.id,
    params: { threadId: 'thread-1' },
  });
});

it('links a channel notification at its message, not at the channel', async () => {
  mocks.channelParams.mockReturnValue({
    params: { channel_message_id: 'message-1' },
  });
  const notification = {
    entity_id: 'channel-1',
    entity_type: 'channel',
    notification_metadata: {
      tag: 'channel_mention',
      content: {
        channelType: 'public',
        messageContent: 'Look',
        messageId: 'message-1',
      },
    },
  } as UnifiedNotification;
  const entity = {
    type: 'channel',
    id: 'channel-1',
    name: 'Ops',
  } as EntityData;

  mocks.writeText.mockResolvedValue(undefined);
  expect(await copyNotificationLink(notification, entity)).toBe(true);

  const link = new URL(copied());
  expect(link.searchParams.get('channel_message_id')).toBe('message-1');
  expect(openedRoute(copied())).toEqual({
    id: legacyContentRoute.id,
    params: { type: 'channel', id: 'channel-1' },
  });
});

it.each([
  ['the file type it names', commentMention('pdf'), 'pdf'],
  ['the task it names', commentMention('md', 'task'), 'task'],
  [
    'a project description by its file type',
    commentMention('md', 'initiative_description'),
    'md',
  ],
  [
    'a project description without a file type as markdown',
    commentMention(undefined, 'initiative_description'),
    'md',
  ],
  [
    'a task assignment',
    {
      entity_id: 'doc-1',
      entity_type: 'document',
      notification_metadata: {
        tag: 'task_assigned',
        content: {
          assignedBy: 'macro|owner@example.com',
          taskId: 'doc-1',
          subType: { type: 'task' },
        },
      },
    } as UnifiedNotification,
    'task',
  ],
  ['markdown when it names no kind', commentMention(), 'md'],
])(
  "without the row's item, opens a document as %s",
  async (_kind, notification, type) => {
    mocks.writeText.mockResolvedValue(undefined);
    expect(await copyNotificationLink(notification)).toBe(true);

    expect(openedRoute(copied())).toEqual({
      id: legacyContentRoute.id,
      params: { type, id: 'doc-1' },
    });
  }
);

it("without the row's item, opens an email notification's thread", async () => {
  const notification = {
    entity_id: 'thread-1',
    entity_type: 'email_thread',
    notification_metadata: {
      tag: 'new_email',
      content: {
        subject: 'Hi',
        snippet: 'Hello',
        threadId: 'thread-1',
        toEmail: 'reader@example.com',
      },
    },
  } as UnifiedNotification;

  mocks.writeText.mockResolvedValue(undefined);
  expect(await copyNotificationLink(notification)).toBe(true);

  expect(openedRoute(copied())).toEqual({
    id: emailThreadRoute.id,
    params: { threadId: 'thread-1' },
  });
});

it('links a Customers discussion at its message on the record', async () => {
  const discussion = {
    entity_id: 'contact-1',
    entity_type: 'crm_contact',
    notification_metadata: {
      tag: 'crm_discussion',
      content: { messageId: 'message-1', threadId: 'message-1' },
    },
  } as UnifiedNotification;
  const entity = {
    type: 'crm_contact',
    id: 'contact-1',
    name: 'Ada Example',
    hidden: false,
  } as EntityData;

  mocks.writeText.mockResolvedValue(undefined);
  expect(await copyNotificationLink(discussion, entity)).toBe(true);
  expect(openedRoute(copied())).toEqual({
    id: legacyContentRoute.id,
    params: { type: 'contact', id: 'contact-1' },
  });
  expect(new URL(copied()).searchParams.get('comment_id')).toBe('message-1');
});

it('copies a pinged calendar event as the calendar copies it', async () => {
  const ping = {
    entity_id: 'event-1',
    entity_type: 'calendar_event',
    notification_metadata: { tag: 'ping', content: { body: 'Agenda is up' } },
  } as UnifiedNotification;
  const entity = {
    type: 'calendar_event',
    id: 'event-1',
    name: 'Standup',
    status: 'confirmed',
  } as EntityData;

  mocks.writeClipboardData.mockResolvedValue(true);
  expect(hasNotificationLink(ping, entity)).toBe(true);
  expect(await copyNotificationLink(ping, entity)).toBe(true);
  const data = mocks.writeClipboardData.mock.calls[0]![0];
  const link = new URL(data['text/plain']!);
  expect(link.pathname).toMatch(/^\/app\/calendar\/(month|week|day)$/);
  expect(link.searchParams.get('s0.calendar.eventId')).toBe('event-1');
  const mention = new DOMParser()
    .parseFromString(data['text/html']!, 'text/html')
    .querySelector('span');
  expect(mention?.getAttribute('data-document-id')).toBe('event-1');
  expect(mention?.getAttribute('data-document-name')).toBe('Standup');
  expect(mention?.getAttribute('data-block-name')).toBe('calendar');
  expect(mention?.getAttribute('data-document-mention')).toBe('true');
  expect(mocks.success).not.toHaveBeenCalled();
  expect(mocks.writeText).not.toHaveBeenCalled();
});

it('copies a Members link scoped to the team the member joined', async () => {
  const teamId = '019a0000-0000-7000-8000-0000000000aa';
  const notification: UnifiedNotification = {
    id: 'notice-1',
    entity_id: teamId,
    entity_type: 'team',
    notification_event_type: 'team_member_joined',
    notification_metadata: {
      tag: 'team_member_joined',
      content: {
        teamId,
        teamName: 'Example team',
        memberId: 'macro|member@example.com',
        memberName: null,
        joinMethod: 'inviteLink',
      },
    },
    created_at: '2026-11-25T00:00:00Z',
    updated_at: '2026-11-25T00:00:00Z',
    sent: true,
    state: 'unseen',
  };

  mocks.writeText.mockResolvedValue(undefined);
  expect(await copyNotificationLink(notification)).toBe(true);
  expect(openedRoute(copied())).toEqual({
    id: settingsRoute.id,
    params: { tab: 'team-members', teamId },
  });
  expect(
    hasNotificationLink({ ...notification, entity_id: 'different-team' })
  ).toBe(false);
});

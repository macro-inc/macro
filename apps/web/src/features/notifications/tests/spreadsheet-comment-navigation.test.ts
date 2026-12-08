vi.mock('../notification-helpers', () => ({
  isChannelNotification: () => false,
}));
vi.mock('../notification-source', () => ({
  CHANNEL_EVENT_TYPES: [
    'channel_mention',
    'channel_message_send',
    'channel_message_reply',
    'document_mention',
  ],
}));
vi.mock('../notification-stacking', () => ({
  getMostRecentNotification: vi.fn(),
  stackNotifications: vi.fn(),
}));

import { paneRoute } from '@app/routes/app-route';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { openShareModal } from '@core/component/TopBar/shareModal';
import { isFeatureEnabled } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fetchAccessRequestState } from '@queries/access-requests/requests';
import { fetchDocumentMetadata } from '@queries/storage/document-metadata';
import { expect, it, vi } from 'vitest';
import type { UnifiedNotification } from '../types';

vi.mock('@app/features/calendar-view/calendar-range', () => ({
  createCalendarRange: vi.fn(),
}));
vi.mock('@app/features/calendar-view/calendar-navigation', () => ({
  openCalendarView: vi.fn(),
}));
vi.mock('@block-channel/utils/link', () => ({
  getChannelParams: vi.fn(),
  navigateToChannelMessage: vi.fn(),
}));
vi.mock('@core/constant/allBlocks', () => ({
  itemToBlockName: (value: { fileType: string }) => value.fileType,
  isBlockAlias: (type: string) => type === 'task',
  resolveBlockAlias: (type: string) => (type === 'task' ? 'md' : type),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: vi.fn(() => false),
}));
vi.mock('@core/constant/featureFlags', () => ({
  isFeatureEnabled: vi.fn(),
  USE_MACRO_PR_SUMMARY_BLOCK: true,
}));
vi.mock('@core/util/url', () => ({ openExternalUrl: vi.fn() }));
vi.mock('@queries/notification/user-notifications', () => ({
  getNotificationById: vi.fn(),
}));
vi.mock('@queries/reminders/reminders', () => ({ getReminderById: vi.fn() }));
vi.mock('@core/component/TopBar/shareModal', () => ({
  openShareModal: vi.fn(),
}));
vi.mock('@queries/access-requests/requests', () => ({
  fetchAccessRequestState: vi.fn(),
}));
vi.mock('@queries/storage/document-metadata', () => ({
  fetchDocumentMetadata: vi.fn(),
}));
vi.mock('../notification-resolvers', () => ({
  DefaultNotificationBlockNameResolver: vi.fn(),
}));

import { openNotification } from '../notification-navigation';

type RecordedSpan = {
  name: string;
  parent?: string;
  attrs: Record<string, unknown>;
  errors: unknown[];
  finished: boolean;
};
type ObservedSpan = {
  setAttr(key: string, value: unknown): void;
  error(error: unknown): void;
  run<T>(operation: () => T): T;
  span<T>(
    name: string,
    operation: (span: ObservedSpan) => Promise<T>
  ): Promise<T>;
};
const traces = vi.hoisted(() => {
  const spans: RecordedSpan[] = [];
  return spans;
});
vi.mock('@macro-inc/observability', async (importOriginal) => {
  const actual =
    await importOriginal<typeof import('@macro-inc/observability')>();
  async function runSpan<T>(
    name: string,
    parent: string | undefined,
    operation: (span: ObservedSpan) => Promise<T>
  ): Promise<T> {
    const record: RecordedSpan = {
      name,
      parent,
      attrs: {},
      errors: [],
      finished: false,
    };
    traces.push(record);
    try {
      return await operation({
        setAttr: (key, value) => {
          record.attrs[key] = value;
        },
        error: (error) => {
          record.errors.push(error);
        },
        run: (operation) => operation(),
        span: (child, operation) => runSpan(child, name, operation),
      });
    } finally {
      record.finished = true;
    }
  }
  return {
    ...actual,
    Telemetry: {
      ...actual.Telemetry,
      error: vi.fn(),
      span: <T>(name: string, operation: (span: ObservedSpan) => Promise<T>) =>
        runSpan(name, undefined, operation),
    },
  };
});

it.each([null, 'view'] as const)(
  'opens request review with stored document metadata when file access is %s',
  async (accessLevel) => {
    traces.splice(0);
    vi.mocked(openShareModal).mockClear();
    vi.mocked(fetchDocumentMetadata)
      .mockReset()
      .mockRejectedValue(new Error('403 Forbidden'));
    vi.mocked(fetchAccessRequestState).mockResolvedValue({
      canReview: true,
      accessLevel,
      owner: 'macro|owner@macro.com',
      supportedLevels: ['view', 'comment', 'edit'],
      requests: [],
      pendingCount: 1,
    });
    const activate = vi.fn();
    const layout = { getSplitByContent: vi.fn(() => ({ activate })) };
    const id = '01a140ad-06d5-7791-8b68-bc128654bbba';
    const notification: UnifiedNotification = {
      id: 'notification',
      entity_id: id,
      entity_type: 'document',
      created_at: '2026-10-15T00:00:00Z',
      updated_at: '2026-10-15T00:00:00Z',
      notification_event_type: 'entity_access_requested',
      state: 'unseen',
      sent: true,
      notification_metadata: {
        tag: 'entity_access_requested',
        content: {
          requestId: 'request',
          revision: 1,
          entityName: 'Private document',
          fileType: 'md',
          accessLevel: 'view',
        },
      },
    };
    const result = await openNotification(
      notification,
      layout as unknown as SplitManager
    );
    expect(result.isOk()).toBe(true);
    expect(layout.getSplitByContent).toHaveBeenCalledWith('md', id);
    expect(activate).toHaveBeenCalledOnce();
    expect(openShareModal).toHaveBeenCalledWith(
      expect.objectContaining({
        id,
        blockAlias: 'md',
        name: 'Private document',
      })
    );
    expect(fetchDocumentMetadata).toHaveBeenCalledTimes(
      accessLevel === null ? 0 : 1
    );
    expect(traces.map(({ name, parent }) => ({ name, parent }))).toEqual([
      { name: 'access_requests.notification.open', parent: undefined },
      {
        name: 'access_requests.notification.state',
        parent: 'access_requests.notification.open',
      },
      {
        name: 'access_requests.notification.metadata',
        parent: 'access_requests.notification.open',
      },
    ]);
    expect(traces[0].attrs).toMatchObject({
      'entity.id': id,
      'notification.id': 'notification',
      'access_request.id': 'request',
      'access_requests.outcome': 'navigation_requested',
    });
    expect(traces[2].attrs['access_requests.outcome']).toBe(
      accessLevel === null ? 'skipped_no_access' : 'fallback'
    );
    expect(traces[2].errors).toHaveLength(accessLevel === null ? 0 : 1);
    expect(traces.every((span) => span.finished)).toBe(true);
    expect(JSON.stringify(traces)).not.toContain('Private document');
    expect(JSON.stringify(traces)).not.toContain('macro|owner@macro.com');
  }
);

it.each([
  'commented_on_document',
  'mentioned_in_document_comment',
  'replied_to_document_comment_thread',
] as const)(
  'opens %s at the spreadsheet comment, including an already open sheet',
  async (tag) => {
    const commentId = '019f862a-84b6-7f00-8000-000000000042';
    const threadId = '019f862a-84b6-7f00-8000-000000000007';
    const navigate = vi.fn();
    const open = vi.fn();
    const activate = vi.fn();
    const layout = {
      getSplitByContent: vi.fn(() => undefined as unknown),
      openWithSplit: open,
      getOrchestrator: () => ({
        getBlockHandle: async () => ({ goToLocationFromParams: navigate }),
      }),
    };
    const notification = {
      entity_id: 'sheet-doc',
      notification_metadata: {
        tag,
        content: { fileType: 'spreadsheet', commentId, threadId },
      },
    } as UnifiedNotification;
    const result = await openNotification(
      notification,
      layout as unknown as SplitManager
    );
    expect(result.isOk()).toBe(true);
    await vi.waitFor(() =>
      expect(navigate).toHaveBeenCalledWith({ comment_id: commentId })
    );
    expect(open).toHaveBeenCalledWith(
      { type: 'spreadsheet', id: 'sheet-doc' },
      expect.anything()
    );
    layout.getSplitByContent.mockReturnValue({ activate });
    open.mockClear();
    navigate.mockClear();
    await openNotification(notification, layout as unknown as SplitManager);
    await vi.waitFor(() =>
      expect(navigate).toHaveBeenCalledWith({ comment_id: commentId })
    );
    expect(activate).toHaveBeenCalledOnce();
    expect(open).not.toHaveBeenCalled();
  }
);

it('on touch, opens a document comment notification with the comment in the document route', async () => {
  vi.mocked(isTouchDevice).mockReturnValue(true);
  const commentId = '019f862a-84b6-7f00-8000-000000000042';
  const open = vi.fn();
  const getBlockHandle = vi.fn();
  const layout = {
    getSplitByContent: vi.fn(() => undefined as unknown),
    openWithSplit: open,
    getOrchestrator: () => ({ getBlockHandle }),
  };
  const notification = {
    entity_id: 'task-doc',
    notification_metadata: {
      tag: 'commented_on_document',
      content: { fileType: 'md', commentId, threadId: commentId },
    },
  } as UnifiedNotification;
  try {
    const result = await openNotification(
      notification,
      layout as unknown as SplitManager
    );
    expect(result.isOk()).toBe(true);
    expect(open).toHaveBeenCalledExactlyOnceWith(
      {
        type: 'md',
        id: 'task-doc',
        entryMetadata: {
          search: {
            'markdown-detail': {
              documentId: ['task-doc'],
              commentId: [commentId],
              seek: [expect.any(String)],
            },
          },
        },
      },
      expect.anything()
    );
    // The page has no handle to take the comment while it opens.
    expect(getBlockHandle).not.toHaveBeenCalled();
  } finally {
    vi.mocked(isTouchDevice).mockReturnValue(false);
  }
});

it('opens a project notification at the exact discussion through the project route the router reuses', async () => {
  vi.mocked(isFeatureEnabled).mockReturnValue(true);
  const projectId = '01992d2f-8444-7000-8000-000000000001';
  const messageId = '01992d2f-8444-7000-8000-000000000002';
  const open = vi.fn();
  const layout = {
    getSplitByContent: vi.fn(() => undefined as unknown),
    openWithSplit: open,
  };
  const notification = {
    entity_id: projectId,
    entity_type: 'initiative',
    notification_metadata: {
      tag: 'initiative_discussion',
      content: { messageId },
    },
  } as UnifiedNotification;
  const result = await openNotification(
    notification,
    layout as unknown as SplitManager,
    true
  );
  expect(result.isOk()).toBe(true);
  expect(open).toHaveBeenCalledExactlyOnceWith(
    {
      type: 'initiative',
      id: projectId,
      entryMetadata: {
        route: paneRoute(
          { id: 'view-tasks', params: {} },
          { id: 'tasks-project', params: { projectId, section: 'overview' } }
        ),
        search: {
          tasks: { tab: ['projects'] },
          project: { discussionId: [messageId] },
        },
      },
    },
    expect.objectContaining({ preferNewSplit: true })
  );
});

vi.mock('@channel/queries/prefetch-channel-target', () => ({
  prefetchChannelTarget: vi.fn(async () => {}),
}));

it('opens a ping linked to a document whose metadata fails to load', async () => {
  vi.mocked(fetchDocumentMetadata)
    .mockReset()
    .mockRejectedValue(new Error('500 Internal Server Error'));
  const activate = vi.fn();
  const layout = { getSplitByContent: vi.fn(() => ({ activate })) };
  const notification = {
    id: 'notification',
    entity_id: 'task-doc',
    entity_type: 'document',
    notification_event_type: 'ping',
    notification_metadata: {
      tag: 'ping',
      content: { body: 'Deploy finished' },
    },
  } as UnifiedNotification;

  const result = await openNotification(
    notification,
    layout as unknown as SplitManager
  );

  expect(result.isOk()).toBe(true);
  expect(fetchDocumentMetadata).toHaveBeenCalledWith('task-doc');
  expect(layout.getSplitByContent).toHaveBeenCalledWith(undefined, 'task-doc');
  expect(activate).toHaveBeenCalledOnce();
});

it('opens a ping about a channel message at that message', async () => {
  const { navigateToChannelMessage } = await import(
    '@block-channel/utils/link'
  );
  const orchestrator = {};
  const layout = { getOrchestrator: () => orchestrator };
  const notification = {
    id: 'notification',
    entity_id: 'channel',
    entity_type: 'channel',
    notification_event_type: 'ping',
    notification_metadata: {
      tag: 'ping',
      content: {
        body: 'Needs an answer',
        message: { messageId: 'reply', threadId: 'root' },
      },
    },
  } as UnifiedNotification;

  const result = await openNotification(
    notification,
    layout as unknown as SplitManager
  );

  expect(result.isOk()).toBe(true);
  expect(navigateToChannelMessage).toHaveBeenCalledWith(
    orchestrator,
    'channel',
    'reply',
    'root',
    expect.objectContaining({ splitManager: layout, preferNewSplit: false })
  );
});

it('opens a ping on a project, an event and a contact', async () => {
  vi.mocked(isFeatureEnabled).mockReturnValue(true);
  const { openCalendarView } = await import(
    '@app/features/calendar-view/calendar-navigation'
  );
  const open = vi.fn(() => ({ status: 'opened' }));
  const layout = { getSplitByContent: vi.fn(), openWithSplit: open };
  const manual = (entity_type: string, entity_id: string) =>
    ({
      id: 'notification',
      entity_id,
      entity_type,
      notification_event_type: 'ping',
      notification_metadata: {
        tag: 'ping',
        content: { body: 'Deploy finished' },
      },
    }) as UnifiedNotification;

  const project = await openNotification(
    manual('initiative', '11111111-1111-4111-8111-111111111111'),
    layout as unknown as SplitManager
  );
  expect(project.isOk()).toBe(true);
  expect(open).toHaveBeenCalledWith(
    expect.objectContaining({
      type: 'initiative',
      id: '11111111-1111-4111-8111-111111111111',
    }),
    expect.anything()
  );

  const event = await openNotification(
    manual('calendar_event', 'event'),
    layout as unknown as SplitManager
  );
  expect(event.isOk()).toBe(true);
  expect(openCalendarView).toHaveBeenCalledWith(
    { eventId: 'event' },
    expect.objectContaining({ manager: layout, openInNewSplit: false })
  );

  open.mockClear();
  const contact = await openNotification(
    manual('crm_contact', 'contact'),
    layout as unknown as SplitManager
  );
  expect(contact.isOk()).toBe(true);
  expect(open).toHaveBeenCalledWith(
    expect.objectContaining({
      type: 'component',
      id: 'companies',
      entryMetadata: expect.objectContaining({
        route: expect.objectContaining({
          matches: expect.arrayContaining([
            {
              id: 'companies-record',
              params: { recordType: 'contact', recordId: 'contact' },
            },
          ]),
        }),
      }),
    }),
    expect.objectContaining({ allowDuplicate: true })
  );
});

import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, type ParentProps } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createComposeContext } from '../email-compose/tests/capabilities';
import type { UnifiedNotification } from '../notifications/types';
import {
  type EmailThreadViewContext,
  useEmailThreadViewContext,
} from './context/email-thread-view-context';
import { EmailThread } from './email-thread';
import { createThreadContext, message, thread } from './tests/fixtures';
import { EmailParticipants } from './views/email-participants';

const mocks = vi.hoisted(() => ({
  query: vi.fn(),
  source: vi.fn(),
  rendering: vi.fn<(rendering: EmailThreadViewContext['rendering']) => void>(),
  started: [] as Promise<void>[],
  notificationListeners: new Set<(notification: UnifiedNotification) => void>(),
}));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => <span /> }));
vi.mock('@app/features/email-message/components/email-user-tooltip', () => ({
  EmailUserTooltip: (props: ParentProps) => <>{props.children}</>,
}));
vi.mock('@property/tags', () => ({
  InlineFetchedEntityTagsPill: () => null,
  LabelsMenuPill: () => null,
}));
vi.mock('@queries/email/thread-labels', () => ({
  useShownThreadLabels: () => () => [],
}));
vi.mock('@queries/email/thread', () => ({ useThreadQuery: mocks.query }));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({
    subscribe: (listener: (notification: UnifiedNotification) => void) => {
      mocks.notificationListeners.add(listener);
      return () => mocks.notificationListeners.delete(listener);
    },
  }),
}));
vi.mock('@notifications', async () => {
  const helpers = await vi.importActual<
    typeof import('../notifications/notification-helpers')
  >('../notifications/notification-helpers');
  return {
    createEffectOnEntityTypeNotification:
      helpers.createEffectOnEntityTypeNotification,
  };
});
vi.mock('@core/context/user', () => ({
  useEmail: () => () => 'viewer@example.com',
  useUserContext: () => ({ isLoading: () => false }),
}));
const [linksLoaded, setLinksLoaded] = createSignal(true);
vi.mock('@queries/email/link', () => ({
  useEmailLinksQuery: () => ({
    get isPending() {
      return !linksLoaded();
    },
    get isLoading() {
      return !linksLoaded();
    },
    get data() {
      return linksLoaded()
        ? {
            links: [
              { id: 'primary', email_address: 'viewer@example.com' },
              { id: 'inbox', email_address: 'viewer@outlook.example' },
            ],
          }
        : undefined;
    },
  }),
}));
vi.mock('../email-compose/compose-adapter', () => ({
  createEmailComposeContext: () => createComposeContext(),
}));
vi.mock('../email-compose/compose-host-adapter', () => ({
  createEmailComposeHost: () => ({}),
}));
vi.mock('../email-message/attachment-action-adapter', () => ({
  createEmailAttachmentOpener: () => vi.fn(),
}));
vi.mock('../email-message/rendering-adapter', () => ({
  createEmailRenderingContext: () => ({}),
}));
vi.mock('../email-message/sender-icon-adapter', () => ({
  EmailSenderIcon: () => null,
}));
vi.mock('./calendar-invitation', () => ({
  EmailCalendarInvitation: () => null,
}));
vi.mock('./read-receipts', () => ({
  createThreadReadReceipts: () => () => undefined,
}));
vi.mock('./thread-action-adapter', () => ({
  createThreadActionAdapter: vi.fn(),
}));
vi.mock('./views/email-thread', () => ({
  EmailThreadView: () => {
    const context = useEmailThreadViewContext();
    const source = context.thread.source;
    mocks.source(source);
    mocks.rendering(context.rendering);
    return (
      <div>
        <EmailParticipants />
        <span data-testid="body">
          {source.thread()?.messages[0]?.body_text}
        </span>
        <button onClick={() => mocks.started.push(source.fetchOlder())}>
          Older
        </button>
        <button onClick={() => mocks.started.push(source.refresh())}>
          Refresh
        </button>
      </div>
    );
  },
}));

function newEmail(threadId: string): UnifiedNotification {
  return {
    id: crypto.randomUUID(),
    entity_id: threadId,
    entity_type: 'email_thread',
    created_at: '2026-12-02T09:30:00Z',
    updated_at: '2026-12-02T09:30:00Z',
    state: 'unseen',
    sent: true,
    notification_event_type: 'new_email',
    notification_metadata: {
      tag: 'new_email',
      content: { threadId, snippet: '', subject: '', toEmail: '' },
    },
  };
}

afterEach(() => {
  cleanup();
  setLinksLoaded(true);
  vi.clearAllMocks();
  mocks.started.length = 0;
});

describe('email thread query ownership', () => {
  it('renders and observes the load gate source without starting another query', async () => {
    mocks.query.mockImplementation(() => {
      throw new Error('Duplicate thread query');
    });
    const [snapshot, setSnapshot] = createSignal(
      thread([message('first', { body_text: 'Cached body' })])
    );
    const fetchOlder = vi.fn(async () => {});
    const refresh = vi.fn(async () => {});
    const source = createThreadContext({
      thread: snapshot,
      fetchOlder,
      refresh,
    }).source;
    const view = render(() => (
      <EmailThread title="Subject" threadId={source.id} source={source} />
    ));
    expect(screen.getByTestId('body').textContent).toBe('Cached body');
    expect(mocks.source.mock.calls[0][0]).toMatchObject({
      id: source.id,
      fetchOlder,
      refresh,
    });
    expect(mocks.query).not.toHaveBeenCalled();

    setSnapshot(thread([message('first', { body_text: 'Updated body' })]));
    expect(screen.getByTestId('body').textContent).toBe('Updated body');
    fireEvent.click(screen.getByText('Older'));
    fireEvent.click(screen.getByText('Refresh'));
    expect(fetchOlder).toHaveBeenCalledOnce();
    expect(refresh).toHaveBeenCalledOnce();
    view.unmount();
    await Promise.all(mocks.started);
  });

  it('reads the thread again when new mail lands in it', () => {
    mocks.query.mockImplementation(() => {
      throw new Error('Duplicate thread query');
    });
    const refresh = vi.fn(async () => {});
    const source = createThreadContext({
      thread: () => thread([message('first')]),
      refresh,
    }).source;
    render(() => (
      <EmailThread title="Subject" threadId={source.id} source={source} />
    ));

    const deliver = (notification: UnifiedNotification) => {
      for (const listener of mocks.notificationListeners)
        listener(notification);
    };
    deliver(newEmail('another-thread'));
    expect(refresh).not.toHaveBeenCalled();
    deliver(newEmail(source.id()));
    expect(refresh).toHaveBeenCalledOnce();
  });

  it("labels the thread's inbox address, not the Macro login, as Me", () => {
    setLinksLoaded(false);
    const source = createThreadContext({
      thread: () =>
        thread([
          message('first', {
            from: { email: 'viewer@example.com' },
            to: [{ email: 'viewer@outlook.example' }],
          }),
        ]),
    }).source;
    render(() => (
      <EmailThread title="Subject" threadId={source.id} source={source} />
    ));
    expect(screen.queryByText('Me')).toBeNull();
    setLinksLoaded(true);
    const participants = screen
      .getAllByRole('listitem')
      .map((node) => node.textContent)
      .filter(Boolean);
    expect(participants).toEqual(['viewer', 'Me']);
  });

  it('lets only copies the viewer received load read-receipt pixels', () => {
    const source = createThreadContext({
      thread: () => thread([message('first')]),
    }).source;
    render(() => (
      <EmailThread title="Subject" threadId={source.id} source={source} />
    ));
    const show = mocks.rendering.mock.calls[0][0].showReadReceiptPixel;
    expect(show?.(message('received'))).toBe(true);
    expect(show?.(message('sent', { from: { email: 'me@example.com' } }))).toBe(
      false
    );
  });
});

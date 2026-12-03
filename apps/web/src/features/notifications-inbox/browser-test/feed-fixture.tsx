// What the `?feed` page's cards embed: the app's own components over synthetic
// data, with no network. The channel thread, the channel input, the comment
// thread and the email thread view are the real ones; only the data under them
// is made up here, and what they try to write is recorded for the tests.
import { makeMuteAction } from '@app/features/next-soup/actions/make-mute-action';
import { EmailThreadLoadGate } from '@block-email/component/EmailThreadLoadGate';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { EMAIL_SERVICE_EMBEDDED_HOSTS } from '@core/constant/servers';
import type { BlockOrchestrator } from '@core/orchestrator';
import { $dfs } from '@lexical/utils';
import { createNoopLiveSyncSource } from '@macro-inc/collaboration/collab/source';
import { $createCommentNode, $isCommentNode } from '@macro-inc/lexical-core';
import { markdownToLoroSnapshot } from '@macro-inc/lexical-core/markdown-loro-snapshot';
import {
  DocumentNotificationReadMarker,
  type NotificationSource,
} from '@notifications';
import { MessageNotificationIndexContext } from '@notifications/components/MarkMessageNotifications';
import type { UnifiedNotification } from '@notifications/types';
import { indexUnreadMessageNotifications } from '@notifications/unread-message-notifications';
import { useAgentSessionSubscription } from '@queries/agent-session/subscription';
import { userNameCache } from '@queries/auth/user-name-cache-runtime';
import { channelKeys } from '@queries/channel/keys';
import { queryClient } from '@queries/client';
import { messageKeys } from '@queries/messages/keys';
import { entityKeys } from '@queries/storage/keys';
import {
  connectionGatewayClient,
  useEntitySubscription,
} from '@service-connection/client';
import { UntrackedEntitiesProvider } from '@service-connection/untracked';
import type {
  Message,
  MessageListItem,
  MessageParent,
  MessageThread,
} from '@service-storage/messages';
import { $isTextNode } from 'lexical';
import { okAsync, ResultAsync } from 'neverthrow';
import { createEffect, onCleanup } from 'solid-js';
import {
  MarkdownDocument,
  MarkdownDocumentContent,
} from '../../block-md/component/MarkdownDocument';
import { useMarkdownDocument } from '../../block-md/context/markdown-document-context';
import type { MarkdownDocumentKind } from '../../block-md/types';
import type { EmailComposeContext } from '../../email-compose/context/compose-capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { readReceiptPixelPrefixes } from '../../email-message/core/read-receipt';
import { createEmailRenderingContext } from '../../email-message/rendering-adapter';
import { EmailSenderIcon } from '../../email-message/sender-icon-adapter';
import {
  createThreadContext,
  message as emailMessage,
  thread as emailThread,
} from '../../email-thread/tests/fixtures';
import { EmailThreadSurface } from '../../email-thread/views/email-thread-surface';
import type {
  FeedAgentSessionProps,
  FeedCommentThreadProps,
  FeedDocumentProps,
  FeedEmailThreadProps,
  FeedPullRequestProps,
  NotificationsFeedHost,
} from '../context/notifications-feed-host';
import type { NotificationInboxRow } from '../context/notifications-inbox-context';
import { InboxCommentThread } from '../inbox-comment-thread';
import { InboxDocumentView } from '../inbox-document';
import { InboxEmailThreadFrame } from '../inbox-email-thread';
import { InboxMessageThread } from '../inbox-message-thread';
import { InboxReplyComposer } from '../inbox-reply-composer';

declare global {
  interface Window {
    /**
     * Reads the page answers itself, by the end of their path: a body, or a
     * function of the request’s URL that returns one, or a promise of one.
     */
    __fixtureResponses: Record<string, unknown>;
    /**
     * Each parent a mounted view told the gateway it has open, as
     * `open channel:<id>`: what lists the reader among its live viewers.
     */
    __tracked: string[];
    /** Every write the page asked a service for: method, path and body. */
    __fixtureWrites: string[];
    /** Each notification a mounted message marked read, in order. */
    __notificationsRead: string[];
    /** What each Copy Link copied a link to, in order. */
    __inboxCopied: string[];
    /** Each email thread Mark Unread was chosen for, in order. */
    __inboxMarkedUnread: string[];
  }
}
window.__notificationsRead = [];
window.__tracked = [];
// Tracking is sent over the gateway's socket, which the tests block: it is
// recorded where every view hands it over.
const trackEntity = connectionGatewayClient.trackEntity;
connectionGatewayClient.trackEntity = (message) => {
  window.__tracked.push(
    `${message.action} ${message.entity_type}:${message.entity_id}`
  );
  return trackEntity(message);
};
window.__inboxCopied = [];
window.__inboxMarkedUnread = [];

export const idOf = (name: string) =>
  `macro|${name.toLowerCase()}@example.test`;
const VIEWER = 'macro|viewer@example.test';

/** The people the feed's messages are from, as the app's name cache holds them. */
export function seedPeople(names: readonly string[]) {
  for (const name of names) {
    userNameCache()
      .control(idOf(name))
      .mutate({ id: idOf(name), first_name: name, last_name: null });
  }
  userNameCache()
    .control(VIEWER)
    .mutate({ id: VIEWER, first_name: 'Viewer', last_name: null });
}

/**
 * The notification source the page's components share. Nothing here reads the
 * notification feed; a message that marks its notifications read is recorded.
 */
export const FIXTURE_NOTIFICATION_SOURCE = {
  mutedEntities: () => [],
  notifications: () => [],
  notificationsByEntity: () => ({}),
  isLoading: () => false,
  isEnabled: () => false,
  _notificationsQuery: { isStarted: false },
  markAsRead: async (notification: UnifiedNotification) => {
    window.__notificationsRead.push(notification.id);
  },
  bulkMarkAsRead: async (notifications: UnifiedNotification[]) => {
    window.__notificationsRead.push(
      ...notifications.map((notification) => notification.id)
    );
  },
} as unknown as NotificationSource;

// --- Channel messages -------------------------------------------------------

/** The top-level messages seeded so far, by channel. */
const CHANNEL_MESSAGES = new Map<string, MessageListItem[]>();

type MessageSeed = {
  id: string;
  sender: string;
  at: number;
  text: string;
  reactions?: Message['reactions'];
};

const channelMessage = (parent: MessageParent, seed: MessageSeed): Message => {
  const at = new Date(seed.at).toISOString();
  return {
    id: seed.id,
    parent,
    sender_id: idOf(seed.sender),
    content: seed.text,
    created_at: at,
    updated_at: at,
    attachments: [],
    mentions: [],
    reactions: seed.reactions ?? [],
  };
};

/**
 * A top-level message of a channel with its thread, in the cache as the
 * channel leaves it, and answered from the page when a mounted thread reads it
 * again.
 */
export function seedChannelMessage(
  channelId: string,
  root: MessageSeed,
  replies: readonly MessageSeed[] = [],
  options: {
    /**
     * False: nothing is in the cache, as for a conversation the reader
     * hasn't opened, so a mounted thread reads it from the page.
     */
    cached?: boolean;
    /** How many replies the message carries with it; all of them by default. */
    preview?: number;
    /** How long the page takes to answer a read of the replies. */
    repliesDelayMs?: number;
  } = {}
) {
  const parent: MessageParent = { type: 'channel', id: channelId };
  const message = channelMessage(parent, root);
  const state = {
    created_at: message.created_at,
    updated_at: message.created_at,
    resolved: false,
    root_id: message.id,
    user_id: message.sender_id,
  };
  const thread: MessageThread = {
    root: message,
    state,
    replies: replies.map((reply) => ({
      ...channelMessage(parent, reply),
      thread_id: message.id,
    })),
  };
  const item: MessageListItem = {
    ...message,
    state,
    thread: {
      reply_count: thread.replies.length,
      preview: thread.replies.slice(0, options.preview),
      latest_reply_at: thread.replies.at(-1)?.created_at ?? null,
    },
  };

  const cached = options.cached ?? true;
  queryClient.setQueryData(channelKeys.picture(channelId).queryKey, null);
  if (cached) {
    queryClient.setQueryData(
      messageKeys.messagesByIds(parent, [message.id]).queryKey,
      [item]
    );
  }
  // A mounted thread reads its first message again by id.
  const seeded = [...(CHANNEL_MESSAGES.get(channelId) ?? []), item];
  CHANNEL_MESSAGES.set(channelId, seeded);
  window.__fixtureResponses[`/messages/channel/${channelId}`] = (url: URL) => {
    const selection: { ids?: string[] } = JSON.parse(
      url.searchParams.get('selection') ?? '{}'
    );
    return {
      items: (CHANNEL_MESSAGES.get(channelId) ?? []).filter((entry) =>
        selection.ids?.includes(entry.id)
      ),
      next_cursor: null,
    };
  };
  if (cached) {
    queryClient.setQueryData(
      messageKeys.threadReplies(parent, message.id).queryKey,
      thread
    );
  }
  const delay = options.repliesDelayMs;
  window.__fixtureResponses[
    `/messages/channel/${channelId}/threads/${message.id}`
  ] = delay
    ? () =>
        new Promise<MessageThread>((resolve) =>
          setTimeout(() => resolve(thread), delay)
        )
    : thread;
}

// --- Email ------------------------------------------------------------------

const EMAIL_THREAD_ID = 'office-visit';
const ME = { email: 'viewer@example.test', name: 'Viewer' };
const SENDER = { email: 'sam@example.test', name: 'Sam' };
const COPIED = { email: 'noor@example.test', name: 'Noor' };

// What opening the latest mail would tell its sender: Macro's own
// read-receipt pixel, on an email-service host, and an image on the sender's
// server. Neither may be asked for while the card only shows the thread.
const OPEN_PIXEL = `${
  readReceiptPixelPrefixes(EMAIL_SERVICE_EMBEDDED_HOSTS).find((prefix) =>
    prefix.startsWith('http')
  ) ?? 'https://email.example.test/opens/'
}office-visit.gif`;
const REMOTE_IMAGE = 'https://images.example.test/office.png';

const paragraphs = (text: string) =>
  text
    .split('\n\n')
    .map((block) => `<p>${block.replaceAll('\n', '<br>')}</p>`)
    .join('');

const fromSender = (
  id: string,
  at: string,
  body: string,
  /** Markup after the text: the images a mail carries. */
  images = ''
): EmailMessage =>
  emailMessage(id, {
    thread_db_id: EMAIL_THREAD_ID,
    provider_id: `provider-${id}`,
    created_at: at,
    updated_at: at,
    internal_date_ts: at,
    sent_at: at,
    from: SENDER,
    to: [ME, COPIED],
    subject: 'Office visit',
    body_html_sanitized: `${paragraphs(body)}${images}`,
    body_text: body,
    snippet: body.replaceAll('\n', ' '),
  });

const EMAIL_MESSAGES: EmailMessage[] = [
  fromSender(
    'mail-1',
    '2026-11-10T15:12:00Z',
    'Hello,\n\nI am in town the week of the 16th and would love to stop by the office and meet the team.\n\nCheers,\nSam'
  ),
  fromSender(
    'mail-2',
    '2026-11-13T09:30:00Z',
    'Hello,\n\nFollowing up on my note from Tuesday. Any day that week works on my side.\n\nCheers,\nSam'
  ),
  fromSender(
    'mail-3',
    '2026-11-13T16:05:00Z',
    'One more thing: I put together a short list of ideas after trying the product. Happy to walk you through it.\n\nSam'
  ),
  fromSender(
    'mail-4',
    '2026-11-20T11:48:00Z',
    'Hello,\n\nSorry I missed you last week. I am still keen to talk whenever you have a moment.\n\nCheers,\nSam'
  ),
  fromSender(
    'mail-5',
    '2026-12-01T14:20:00Z',
    'Hello,\n\nCircling back one more time. I am free this week for a call if you have time.\n\nCheers,\nSam',
    // The latest mail, which the thread shows open.
    `<img src="${REMOTE_IMAGE}" width="1" height="1"><img src="${OPEN_PIXEL}" width="1" height="1">`
  ),
];

const DRAFT_TEXT =
  "Hello Sam,\n\nHappy to hop on a quick call Thursday at 3:00pm. Let me know if that works and I'll send an invite.";

const EMAIL_DRAFT: EmailMessage = emailMessage('reply-draft', {
  thread_db_id: EMAIL_THREAD_ID,
  created_at: '2026-12-02T08:10:00Z',
  updated_at: '2026-12-02T08:10:00Z',
  internal_date_ts: '2026-12-02T08:10:00Z',
  from: ME,
  to: [SENDER],
  cc: [COPIED],
  subject: 'Re: Office visit',
  body_html_sanitized: paragraphs(DRAFT_TEXT),
  body_text: DRAFT_TEXT,
  is_draft: true,
  replying_to_id: 'mail-5',
});

const EMAIL_THREAD = emailThread([...EMAIL_MESSAGES, EMAIL_DRAFT], {
  db_id: EMAIL_THREAD_ID,
});

// The compose capabilities as the app's adapters shape them; nothing is sent
// or saved from the fixture.
const COMPOSE: EmailComposeContext = {
  createRecipientSource: undefined,
  drafts: {
    saveDraft: async () => ({
      draftId: 'reply-draft',
      threadId: EMAIL_THREAD_ID,
      inboxId: 'inbox',
    }),
    transferDraft: async () => ({
      draftId: 'transferred-draft',
      threadId: 'transferred-thread',
      attachments: [],
    }),
    deleteDraft: async () => {},
    restoreDraft: async () => {},
  },
  attachmentStorage: {
    uploadAttachments: async () => {},
    completeAttachment: async () => {},
    addForwardedAttachments: async () => {},
    removeAttachment: async () => {},
    removeForwardedAttachment: async () => {},
  },
  delivery: {
    sendMessage: async () => ({ inboxId: 'inbox' }),
    unschedule: async () => {},
    schedule: async () => {},
    archive: async () => {},
    undoSend: async () => {},
  },
  draftLifecycle: {
    observe: () => ({
      state: () => undefined,
      refresh: async () => undefined,
    }),
  },
  notices: {
    feedback: {
      success: () => undefined,
      failure: () => undefined,
      alert: () => undefined,
      dismiss: () => {},
    },
    blockingNotice: async () => {},
    confirm: async () => false,
    reportError: () => {},
  },
  accounts: {
    inboxes: () => [{ id: 'inbox', email_address: ME.email, settings: {} }],
    loading: () => false,
    failed: () => false,
    primaryId: () => 'inbox',
  },
  connectivity: { looksOffline: () => false },
  presentation: {
    viewerLoading: () => false,
    onUpgrade: () => {},
    prepareSignatureLinks: () => {},
    isTouch: () => false,
    isMobile: () => false,
    scheduleEnabled: false,
  },
  editorFiles: {
    readDroppedFiles: () => {},
    makePublic: () => {},
    uploadEditorFiles: () => {},
    uploadDocuments: async () => [],
  },
  viewerEmail: () => ME.email,
  recipients: () => [],
  recipientName: (id) => id,
  hasPaidAccess: () => true,
  recordMention: () => {},
};

/**
 * The feed's email thread as the app's entry composes it (`InboxEmailThread`):
 * the real load gate, holding its read marker until the row is shown, around
 * the real thread view in the card's frame. The thread and the compose
 * capabilities are synthetic, where the entry reads the thread's own query.
 */
function FixtureEmailThread(props: FeedEmailThreadProps) {
  const notificationSource = useGlobalNotificationSource();
  const rendering = createEmailRenderingContext();
  let frame: HTMLDivElement | undefined;
  return (
    <div class="relative min-h-24 min-w-0">
      <EmailThreadLoadGate
        result={{
          data: () => EMAIL_THREAD,
          error: () => undefined,
          isPending: () => false,
        }}
        notificationSource={notificationSource}
        threadId={props.threadId}
        holdRead={!props.opened}
        onRetry={() => {}}
      >
        <EmailThreadSurface
          title="Office visit"
          hideSubject
          holdOpenSignals={!props.opened}
          threadId={() => props.threadId}
          context={{
            thread: {
              ...createThreadContext({ thread: () => EMAIL_THREAD }),
              viewerEmail: () => ME.email,
            },
            compose: COMPOSE,
            rendering: {
              renderAvatar: (message) => <EmailSenderIcon message={message} />,
              // The reader's own copy: read, it counts as an open.
              showReadReceiptPixel: () => true,
            },
          }}
          emailRendering={rendering}
          host={{
            focusContainer: () => frame?.focus({ preventScroll: true }),
            returnToList: () => {},
          }}
          frame={(content) => (
            <InboxEmailThreadFrame
              ref={(element) => {
                frame = element;
              }}
            >
              {content()}
            </InboxEmailThreadFrame>
          )}
        />
      </EmailThreadLoadGate>
    </div>
  );
}

export const emailRow = (at: number): NotificationInboxRow => ({
  id: 'email-visit',
  type: 'email',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: at,
  actions: [],
  unseen: true,
  count: EMAIL_MESSAGES.length,
  content: {
    entity: {
      type: 'email',
      id: EMAIL_THREAD_ID,
      name: 'Office visit',
      // Read in the mailbox, so the row's More menu offers Mark Unread.
      isRead: true,
      isDraft: false,
      isImportant: false,
      done: false,
      senderName: SENDER.name,
      senderEmail: SENDER.email,
    } as never,
    notifications: [
      {
        id: 'email-visit-1',
        entity_type: 'email',
        entity_id: EMAIL_THREAD_ID,
        created_at: new Date(at).toISOString(),
        notification_event_type: 'new_email',
        notification_metadata: {
          tag: 'new_email',
          content: {
            threadId: EMAIL_THREAD_ID,
            subject: 'Office visit',
            sender: SENDER.email,
            senderName: SENDER.name,
            snippet: 'Circling back one more time.',
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

// --- Document comment -------------------------------------------------------

export const COMMENT_DOCUMENT_ID = '0195c0de-0000-7000-8000-0000000000d1';
const COMMENT_ID = '0195c0de-0000-7000-8000-0000000000d3';
const COMMENT_MARK_ID = '0195c0de-0000-7000-8000-0000000000d2';
const COMMENTED_TEXT =
  'The vault covers billing too, so both go out in one release.';
const DOCUMENT_MARKDOWN = `## Rollout

The vault and billing ship together on launch day. ${COMMENTED_TEXT}

## Checklist

- Turn on the vault for every workspace.
- Move billing to the new invoices.
- Tell support the day before.
`;
export const TASK_ID = '0195c0de-0000-7000-8000-0000000000e1';
const TASK_MARKDOWN = `Turn the vault on for every workspace, then move billing.

## Steps

- Run the migration in dev first.
- Announce the window to support.
`;

/** The documents a card can show, by id: their names and bodies. */
const FIXTURE_DOCUMENTS: Record<string, { name: string; markdown: string }> = {
  [COMMENT_DOCUMENT_ID]: { name: 'Launch plan', markdown: DOCUMENT_MARKDOWN },
  [TASK_ID]: { name: 'Ship the vault', markdown: TASK_MARKDOWN },
};

const COMMENT_PARENT: MessageParent = {
  type: 'document',
  id: COMMENT_DOCUMENT_ID,
};

function seedComment(at: number) {
  const created = new Date(at).toISOString();
  const root: Message = {
    id: COMMENT_ID,
    parent: COMMENT_PARENT,
    sender_id: idOf('Uma'),
    content:
      'Do we want a day between the two, in case billing needs a rollback?',
    created_at: created,
    updated_at: created,
    attachments: [],
    mentions: [],
    reactions: [],
  };
  const thread: MessageThread = {
    root,
    state: {
      created_at: created,
      updated_at: created,
      resolved: false,
      root_id: COMMENT_ID,
      user_id: root.sender_id,
      // Where the document's margin places the thread.
      anchor: {
        type: 'markdown',
        mark_id: COMMENT_MARK_ID,
        marked_text: COMMENTED_TEXT,
      },
    },
    replies: [],
  };
  queryClient.setQueryData(
    messageKeys.threadReplies(COMMENT_PARENT, COMMENT_ID).queryKey,
    thread
  );
  window.__fixtureResponses[
    `/messages/document/${COMMENT_DOCUMENT_ID}/threads/${COMMENT_ID}`
  ] = thread;
  // The document's comment threads, as its own margin lists them.
  window.__fixtureResponses[
    `/messages/document/${COMMENT_DOCUMENT_ID}/timeline`
  ] = {
    entries: [
      {
        type: 'message',
        message: {
          ...root,
          state: thread.state,
          thread: { reply_count: 0, preview: [], latest_reply_at: null },
        },
      },
    ],
    next_cursor: null,
    previous_cursor: null,
  };
  // The reader may comment: the thread's reply input shows.
  queryClient.setQueryData(
    entityKeys.documentAccessLevel(COMMENT_DOCUMENT_ID).queryKey,
    'comment'
  );
}

const commentNotification = (at: number) =>
  ({
    id: 'doc-comment-1',
    entity_type: 'document',
    entity_id: COMMENT_DOCUMENT_ID,
    sender_id: idOf('Uma'),
    created_at: new Date(at).toISOString(),
    state: 'unseen',
    notification_event_type: 'commented_on_document',
    notification_metadata: {
      tag: 'commented_on_document',
      content: {
        documentName: 'Launch plan',
        fileType: 'md',
        owner: idOf('Leo'),
        commentId: COMMENT_ID,
        threadId: COMMENT_ID,
        text: 'Do we want a day between the two, in case billing needs a rollback?',
      },
    },
  }) as unknown as UnifiedNotification;

export const commentRow = (at: number): NotificationInboxRow => {
  seedComment(at);
  return {
    id: 'doc-comment',
    type: 'discussion_messages',
    alsoListedAs: [],
    revision: 'rev',
    latestAt: at,
    actor: { kind: 'user', id: idOf('Uma') },
    actions: [],
    unseen: true,
    count: 1,
    content: {
      entity: {
        type: 'document',
        id: COMMENT_DOCUMENT_ID,
        name: 'Launch plan',
        fileType: 'md',
      } as never,
      notifications: [commentNotification(at)],
    },
  };
};

/**
 * A task assigned to the reader: its card shows the task itself, a picture of
 * its body read from the document service until the row is shown.
 */
export const taskRow = (at: number): NotificationInboxRow => {
  window.__fixtureResponses[`/documents/${TASK_ID}/markdown`] = {
    markdown: TASK_MARKDOWN,
    revision: 'fixture',
  };
  return {
    id: 'task-ship',
    type: 'task',
    alsoListedAs: [],
    revision: 'rev',
    latestAt: at,
    actor: { kind: 'user', id: idOf('Leo') },
    actions: [],
    unseen: true,
    count: 1,
    content: {
      entity: {
        type: 'document',
        id: TASK_ID,
        name: 'Ship the vault',
        fileType: 'md',
        subType: { type: 'task' },
      } as never,
      notifications: [
        {
          id: 'task-ship-1',
          entity_type: 'document',
          entity_id: TASK_ID,
          sender_id: idOf('Leo'),
          created_at: new Date(at).toISOString(),
          state: 'unseen',
          notification_event_type: 'task_assigned',
          notification_metadata: {
            tag: 'task_assigned',
            content: { taskName: 'Ship the vault' },
          },
        } as unknown as UnifiedNotification,
      ],
    },
  };
};

const PULL_REQUEST_ID = '0195c0de-0000-7000-8000-0000000000f1';

/** A review asked of the reader on a GitHub pull request. */
export const pullRequestRow = (at: number): NotificationInboxRow => ({
  id: 'pr-review',
  type: 'pull_request',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: at,
  actor: { kind: 'user', id: idOf('Mara') },
  actions: [],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'foreign',
      foreignSource: 'github_pull_request',
      id: PULL_REQUEST_ID,
      name: 'Turn on the vault',
      metadata: {
        number: 42,
        name: 'Turn on the vault',
        owner: 'example',
        repo: 'app',
        url: 'https://github.com/example/app/pull/42',
        status: 'open',
      },
    } as never,
    notifications: [
      {
        id: 'pr-review-1',
        entity_type: 'foreign_entity',
        entity_id: PULL_REQUEST_ID,
        sender_id: idOf('Mara'),
        created_at: new Date(at).toISOString(),
        state: 'unseen',
        notification_event_type: 'github_review_requested',
        notification_metadata: {
          tag: 'github_review_requested',
          content: {
            owner: 'example',
            repo: 'app',
            number: 42,
            title: 'Turn on the vault',
            displayName: 'Mara',
          },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

const AGENT_SESSION_ID = '0195c0de-0000-7000-8000-0000000000a1';

/** An agent session that finished its turn. */
export const agentSessionRow = (at: number): NotificationInboxRow => ({
  id: 'agent-migration',
  type: 'agent',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: at,
  actor: { kind: 'agent', name: 'Builder' },
  actions: [],
  unseen: true,
  count: 1,
  content: {
    entity: {
      type: 'agent_session',
      id: AGENT_SESSION_ID,
      name: 'Vault migration',
    } as never,
    notifications: [
      {
        id: 'agent-migration-1',
        entity_type: 'agent_session',
        entity_id: AGENT_SESSION_ID,
        sender_id: null,
        created_at: new Date(at).toISOString(),
        state: 'unseen',
        notification_event_type: 'agent_session_settled',
        notification_metadata: {
          tag: 'agent_session_settled',
          content: { sessionName: 'Vault migration' },
        },
      } as unknown as UnifiedNotification,
    ],
  },
});

/**
 * The app's own comment thread entry, over the one unread notification the
 * comment has: in the app that index is a live read of the document's
 * notifications. A visible comment marks it read unless its card holds reads.
 */
function FixtureCommentThread(props: FeedCommentThreadProps) {
  const index = indexUnreadMessageNotifications([commentNotification(0)]);
  return (
    <MessageNotificationIndexContext.Provider value={() => index}>
      <InboxCommentThread {...props} />
    </MessageNotificationIndexContext.Provider>
  );
}

/**
 * Puts the comment's mark on its sentence once the document's text is in the
 * editor, as the saved document carries it.
 */
function MarkCommentedText() {
  const { state } = useMarkdownDocument();
  createEffect(() => {
    const editor = state.editor.md.editor;
    if (!editor) return;
    const mark = () =>
      editor.update(() => {
        const nodes = $dfs().map(({ node }) => node);
        if (nodes.some($isCommentNode)) return;
        const target = nodes
          .filter($isTextNode)
          .find((node) => node.getTextContent().includes(COMMENTED_TEXT));
        if (!target) return;

        const start = target.getTextContent().indexOf(COMMENTED_TEXT);
        const text = target
          .splitText(start, start + COMMENTED_TEXT.length)
          .find((part) => part.getTextContent() === COMMENTED_TEXT);
        if (!text) return;
        const comment = $createCommentNode({ ids: [COMMENT_MARK_ID] });
        text.insertBefore(comment);
        comment.append(text);
      });
    mark();
    onCleanup(editor.registerUpdateListener(mark));
  });
  return null;
}

/**
 * The commented document as its block mounts it, without the block's loader:
 * the real document view over a local snapshot, with its real margin comment
 * thread, the block's own read marker, which marks the document's
 * notifications read as it mounts, and the block's own tracking.
 */
function FixtureDocument(props: {
  documentId: string;
  kind: MarkdownDocumentKind;
}) {
  const notificationSource = useGlobalNotificationSource();
  const document = () => FIXTURE_DOCUMENTS[props.documentId];
  // An open document tracks itself, as its block's container does.
  useEntitySubscription(() => ({
    entity_type: 'document',
    entity_id: props.documentId,
  }));
  const doInitialSync = () =>
    ResultAsync.fromSafePromise(
      markdownToLoroSnapshot(document()?.markdown ?? '')
    ).andThen((snapshot) =>
      okAsync({ snapshot: snapshot!, awareness: new Uint8Array() })
    );
  return (
    <div data-fixture-document="" class="size-full min-w-0 overflow-hidden">
      <MarkdownDocument
        documentId={props.documentId}
        kind={props.kind}
        documentSource={{
          type: 'sync',
          source: createNoopLiveSyncSource(props.documentId),
        }}
        permissions={{ canComment: true, canEdit: true, isOwner: false }}
        persistedName={document()?.name}
        fallbackName={undefined}
      >
        <DocumentNotificationReadMarker
          notificationSource={notificationSource}
          documentId={props.documentId}
        />
        <MarkCommentedText />
        <MarkdownDocumentContent doInitialSync={doInitialSync} />
      </MarkdownDocument>
    </div>
  );
}

/**
 * A document's or task's card, the app's own, whose editor is the fixture's
 * document over a local snapshot in place of a loaded one.
 */
function FixtureDocumentCard(props: FeedDocumentProps) {
  return (
    <InboxDocumentView
      {...props}
      editor={(documentId, kind) => (
        <FixtureDocument documentId={documentId} kind={kind} />
      )}
    />
  );
}

/**
 * Stands in for a PR's status and page, which read GitHub's data through the
 * app's GraphQL cache: it shows whether the card has it expanded.
 */
function FixturePullRequest(props: FeedPullRequestProps) {
  return (
    <div
      data-fixture-pull-request={props.foreignEntityId}
      data-expanded={props.expanded ? '' : undefined}
    >
      {props.expanded ? 'The whole pull request' : 'Open · +12 −3'}
    </div>
  );
}

/**
 * Stands in for an agent session's transcript and composer, which follow the
 * session's own log: it asks the gateway for the session's live frames as the
 * session's view does, under the card's hold, which must keep that from
 * reaching the gateway until the card is opened.
 */
function FixtureAgentSession(props: FeedAgentSessionProps) {
  return (
    <UntrackedEntitiesProvider value={() => !props.opened}>
      <AgentSessionTracking sessionId={props.sessionId} />
      <div data-fixture-agent-session={props.sessionId}>
        The agent finished the migration.
      </div>
    </UntrackedEntitiesProvider>
  );
}

function AgentSessionTracking(props: { sessionId: string }) {
  useAgentSessionSubscription(() => props.sessionId);
  return null;
}

/**
 * The orchestrator the shown row's preview mounts its block through: the
 * commented document is the only block the feed's page opens.
 */
export const FIXTURE_ORCHESTRATOR = {
  createBlockInstance: (type: string, id: string) => ({
    key: `${type}:${id}`,
    type,
    id,
    element: () => (
      <FixtureDocument documentId={COMMENT_DOCUMENT_ID} kind="document" />
    ),
    isMounted: () => true,
  }),
  getBlockHandle: async () => undefined,
} as unknown as BlockOrchestrator;

// --- The host ---------------------------------------------------------------

/**
 * The feed's host as the app builds it, over the fixture's data. Copy Link and
 * Mark Unread are recorded instead of reaching the clipboard and the mailbox.
 */
export function createFixtureFeedHost(): NotificationsFeedHost {
  const notificationSource = useGlobalNotificationSource();
  const mute = makeMuteAction({ notificationSource: () => notificationSource });
  return {
    ReplyComposer: InboxReplyComposer,
    MessageThread: InboxMessageThread,
    EmailThread: FixtureEmailThread,
    CommentThread: FixtureCommentThread,
    PullRequest: FixturePullRequest,
    AgentSession: FixtureAgentSession,
    Document: FixtureDocumentCard,
    muteMenu: (entity) =>
      mute.canExecute(entity) ? mute.menu([entity]) : undefined,
    copyLink: async (entity) => {
      window.__inboxCopied.push(`${entity.type}:${entity.id}`);
      return true;
    },
    markUnread: (entity) =>
      entity.type === 'email' && entity.isRead
        ? () => {
            window.__inboxMarkedUnread.push(entity.id);
          }
        : undefined,
  };
}

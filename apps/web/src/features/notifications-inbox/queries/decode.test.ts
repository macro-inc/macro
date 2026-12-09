import { isWithNotification } from '@entity/types/notification';
import type {
  NotificationInboxActorKind,
  NotificationInboxEntryFieldsFragment,
  NotificationInboxRowActionKind,
  NotificationInboxRowType,
} from '@service-storage/graphql/generated/graphql';
import { describe, expect, it, vi } from 'vitest';
import { ALL_INBOX_ROW_TYPES } from '../core/inbox-filters';
import { describeInboxCard } from '../primitives/describe-row';
import { rowEntity } from '../primitives/row-entity';
import { commentNotification, inboxEntry } from '../tests/wire';
import {
  encodeClearScope,
  encodeInboxScope,
  toInboxClear,
  toInboxGroup,
  toRowType,
} from './decode';
import { parseInboxClearUpdate } from './inbox-clear-update';

// Row mapping imports allBlocks, which loads every block module; one of them
// opens a websocket that jsdom rejects after the test ends.
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: () => 'Untitled',
  itemToSafeName: (item: { name?: string }) => item.name ?? 'Untitled',
}));

/** A channel's inbox entry holding one thread row with one reply. */
const threadRowEntry = () =>
  ({
    groupId: 'channel:ch-a',
    sortAt: '2026-02-01T10:09:00Z',
    entity: {
      __typename: 'GraphqlSoupChannel',
      id: 'ch-a',
      entityType: 'CHANNEL',
      channelName: 'General',
      channelType: 'PUBLIC',
      ownerId: 'macro|viewer@example.com',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
      participants: [],
    },
    rows: [
      {
        id: 'channel:ch-a#thread:root',
        rowType: 'CHANNEL_THREAD',
        alsoListedAs: [],
        revision: 'rev',
        latestAt: '2026-02-01T10:09:00Z',
        unseen: true,
        count: 1,
        actor: null,
        actions: [],
        notifications: [
          {
            ...commentNotification('ch-a', 'n-1', '2026-02-01T10:09:00Z'),
            eventType: 'channel_message_reply',
            entityType: 'CHANNEL',
            targetEntityType: 'CHANNEL',
            metadata: {
              __typename: 'GraphqlChannelReplyMetadata',
              channelReplyThreadId: 'root',
              channelReplyMessageId: 'reply',
              channelReplyUserId: 'macro|colleague@example.com',
              channelReplySenderDisplayName: null,
              channelReplyMessageContent: 'on it',
              channelReplyHasAttachments: false,
              channelReplyThreadParentSenderId: null,
              channelReplyChannelType: 'PUBLIC',
              channelReplyChannelName: 'General',
              channelReplySenderProfilePictureUrl: null,
            },
          },
        ],
      },
    ],
  }) as unknown as NotificationInboxEntryFieldsFragment;

describe('toInboxGroup', () => {
  it('gives a row’s entity the accessor that navigation helpers read', () => {
    const [row] =
      toInboxGroup(
        inboxEntry({
          docId: 'doc-a',
          sortAt: '2026-02-01T10:09:00Z',
          rows: [
            {
              id: 'document:doc-a#discussion_thread:c1',
              rowType: 'DISCUSSION_THREAD',
              latestAt: '2026-02-01T10:09:00Z',
              notificationIds: ['c1'],
            },
          ],
        })
      )?.rows ?? [];

    expect(row && isWithNotification(rowEntity(row))).toBe(true);
  });

  it('points a channel row at the message its newest notification names', () => {
    const [row] = toInboxGroup(threadRowEntry())?.rows ?? [];

    expect(row && rowEntity(row)).toMatchObject({
      type: 'channel',
      target: { messageId: 'reply', threadId: 'root' },
    });
  });

  it('aims a row’s entity at one of its notifications', () => {
    const entry = threadRowEntry();
    const [row] = entry.rows;
    const older = {
      ...row.notifications[0],
      id: 'n-0',
      metadata: {
        ...row.notifications[0].metadata,
        channelReplyMessageId: 'older-reply',
      },
    };
    const group = toInboxGroup({
      ...entry,
      rows: [
        { ...row, count: 2, notifications: [row.notifications[0], older] },
      ],
    } as unknown as NotificationInboxEntryFieldsFragment);
    const decoded = group?.rows[0];
    if (!decoded) throw new Error('row missing');
    expect(rowEntity(decoded)).toMatchObject({
      target: { messageId: 'reply', threadId: 'root' },
    });

    const aimed = rowEntity(decoded, decoded.content.notifications[1]);

    expect(aimed).toMatchObject({
      target: { messageId: 'older-reply', threadId: 'root' },
    });
    expect(isWithNotification(aimed) && aimed.notifications?.()).toEqual([
      decoded.content.notifications[1],
    ]);
  });

  it('turns each row into an inbox row whose entity carries only its notifications', () => {
    const group = toInboxGroup(
      inboxEntry({
        docId: 'doc-a',
        sortAt: '2026-02-01T10:09:00Z',
        rows: [
          {
            id: 'document:doc-a#discussion_mention:t1',
            rowType: 'DISCUSSION_MENTION',
            latestAt: '2026-02-01T10:09:00Z',
            notificationIds: ['n-1', 'n-2'],
          },
          {
            id: 'document:doc-a#task',
            rowType: 'TASK',
            latestAt: '2026-02-01T10:01:00Z',
            unseen: false,
          },
        ],
      })
    );

    expect(group?.groupId).toBe('document:doc-a');
    expect(group?.sortAt).toBe(Date.parse('2026-02-01T10:09:00Z'));
    expect(
      group?.rows.map((row) => ({
        id: row.id,
        type: row.type,
        unseen: row.unseen,
        count: row.count,
        notifications: row.content.notifications.map((n) => n.id),
        entityNotifications: (
          rowEntity(row).notifications as () => { id: string }[]
        )().map((n) => n.id),
      }))
    ).toEqual([
      {
        id: 'document:doc-a#discussion_mention:t1',
        type: 'discussion_mention',
        unseen: true,
        count: 2,
        notifications: ['n-1', 'n-2'],
        entityNotifications: ['n-1', 'n-2'],
      },
      {
        id: 'document:doc-a#task',
        type: 'task',
        unseen: false,
        count: 1,
        notifications: ['n-document:doc-a#task'],
        entityNotifications: ['n-document:doc-a#task'],
      },
    ]);
  });

  it('opens password access requests with their typed review target', () => {
    const entry = inboxEntry({
      docId: 'doc-a',
      sortAt: '2026-02-01T10:09:00Z',
      rows: [
        {
          id: 'password-request:r1',
          rowType: 'PASSWORD_ACCESS_REQUESTED',
          latestAt: '2026-02-01T10:09:00Z',
          actions: [{ kind: 'OPEN', targetId: null, url: null }],
        },
      ],
    });
    entry.rows[0].notifications[0] = {
      ...entry.rows[0].notifications[0],
      eventType: 'password_access_requested',
      metadata: {
        __typename: 'GraphqlPasswordAccessRequestedMetadata',
        passwordAccessRequestedRequestId: 'request-1',
        passwordAccessRequestedTeamId: 'team-1',
        passwordAccessRequestedItemId: 'item-1',
        passwordAccessRequestedItemName: 'Synthetic login',
      },
    };

    const row = toInboxGroup(entry)?.rows[0];
    expect(row?.type).toBe('access_requested');
    expect(row?.actions).toEqual([{ kind: 'open' }]);
    expect(row?.content.notifications[0].notification_metadata).toEqual({
      tag: 'password_access_requested',
      content: {
        requestId: 'request-1',
        teamId: 'team-1',
        itemId: 'item-1',
        itemName: 'Synthetic login',
      },
    });
  });

  it('reads who a row is from and what the viewer can do', () => {
    const group = toInboxGroup(
      inboxEntry({
        docId: 'doc-a',
        sortAt: '2026-02-01T10:09:00Z',
        rows: [
          {
            id: 'document:doc-a#access_requested:r1',
            rowType: 'ACCESS_REQUESTED',
            latestAt: '2026-02-01T10:09:00Z',
            actor: {
              kind: 'USER',
              principalId: 'macro|ana@example.com',
              name: null,
            },
            actions: [
              { kind: 'APPROVE', targetId: 'r1', url: null },
              { kind: 'DENY', targetId: 'r1', url: null },
            ],
          },
          {
            id: 'document:doc-a#agent',
            rowType: 'AGENT',
            latestAt: '2026-02-01T10:08:00Z',
            actor: { kind: 'AGENT', principalId: 'bot-1', name: 'Builder' },
            actions: [{ kind: 'ANSWER', targetId: null, url: null }],
          },
          {
            id: 'document:doc-a#email',
            rowType: 'EMAIL',
            latestAt: '2026-02-01T10:07:00Z',
            actor: null,
          },
        ],
      })
    );

    expect(
      group?.rows.map((row) => ({ actor: row.actor, actions: row.actions }))
    ).toEqual([
      {
        actor: { kind: 'user', id: 'macro|ana@example.com' },
        actions: [
          { kind: 'approve', targetId: 'r1' },
          { kind: 'deny', targetId: 'r1' },
        ],
      },
      {
        actor: { kind: 'agent', name: 'Builder' },
        actions: [{ kind: 'answer' }],
      },
      { actor: undefined, actions: [] },
    ]);
  });

  it('shows values a newer server adds as a generic row, with no author and no button', () => {
    const group = toInboxGroup(
      inboxEntry({
        docId: 'doc-a',
        sortAt: '2026-02-01T10:09:00Z',
        rows: [
          {
            id: 'document:doc-a#suggestion:s1',
            rowType: 'SUGGESTION' as NotificationInboxRowType,
            latestAt: '2026-02-01T10:09:00Z',
            actor: {
              kind: 'TEAM' as NotificationInboxActorKind,
              principalId: null,
              name: null,
            },
            actions: [
              {
                kind: 'SEND' as NotificationInboxRowActionKind,
                targetId: 's1',
                url: null,
              },
              { kind: 'APPROVE', targetId: null, url: null },
              { kind: 'REVIEW', targetId: null, url: null },
              { kind: 'OPEN', targetId: null, url: null },
            ],
          },
        ],
      })
    );

    expect(group?.rows).toHaveLength(1);
    expect(group?.rows[0]).toMatchObject({
      type: 'other',
      actor: { kind: 'other' },
      actions: [{ kind: 'open' }],
    });
  });

  it('reads the kinds a row is also listed under, skipping ones this build does not know', () => {
    const [row] =
      toInboxGroup(
        inboxEntry({
          docId: 'doc-a',
          sortAt: '2026-02-01T10:09:00Z',
          rows: [
            {
              id: 'document:doc-a#top_level',
              rowType: 'DISCUSSION_MENTION',
              alsoListedAs: [
                'DISCUSSION_MESSAGES',
                'SUGGESTION' as NotificationInboxRowType,
              ],
              latestAt: '2026-02-01T10:09:00Z',
            },
          ],
        })
      )?.rows ?? [];

    expect(row?.type).toBe('discussion_mention');
    expect(row?.alsoListedAs).toEqual(['discussion_messages']);
  });

  it('drops an entry without a valid place', () => {
    expect(
      toInboxGroup(inboxEntry({ docId: 'doc-a', sortAt: 'never', rows: [] }))
    ).toBeNull();
  });
});

describe('encodeInboxScope', () => {
  it('reads both access-request kinds without duplicating kinds or reordering ordinary rows', () => {
    expect(
      encodeInboxScope({
        rowTypes: [
          'email',
          'access_requested',
          'task',
          'access_requested',
          'email',
        ],
        unreadOnly: true,
      })
    ).toEqual({
      rowTypes: [
        'EMAIL',
        'ACCESS_REQUESTED',
        'PASSWORD_ACCESS_REQUESTED',
        'TASK',
      ],
      unreadOnly: true,
    });
  });

  it('reads the CRM email sharing row by its own kind, and asks for it as email', () => {
    expect(toRowType('CRM_EMAIL_SHARING_CHANGED')).toBe(
      'email_sharing_changed'
    );
    // A server without the newer kind would refuse a page or clear naming it.
    expect(
      encodeInboxScope({ rowTypes: ['email', 'email_sharing_changed'] })
    ).toEqual({ rowTypes: ['EMAIL'] });
    expect(
      encodeClearScope({
        rowTypes: ['email_sharing_changed'],
        unreadOnly: false,
      })
    ).toEqual({ rowTypes: ['EMAIL'] });
  });

  it('reads every row, new types included, only with no category selection', () => {
    expect(
      encodeInboxScope({ rowTypes: ALL_INBOX_ROW_TYPES, allKinds: true })
    ).toEqual({ rowTypes: [] });
  });

  it('keeps every known kind explicit when every category is selected', () => {
    const scope = encodeInboxScope({ rowTypes: ALL_INBOX_ROW_TYPES });
    // Passwords requests add a kind; CRM email sharing is asked for as email.
    expect(scope.rowTypes).toHaveLength(ALL_INBOX_ROW_TYPES.length);
    expect(scope.rowTypes).toContain('EMAIL');
    expect(scope.rowTypes).toContain('PASSWORD_ACCESS_REQUESTED');
    expect(scope.rowTypes).not.toContain('CRM_EMAIL_SHARING_CHANGED');
  });

  it('narrows the inbox to the chosen rows', () => {
    expect(encodeInboxScope({ rowTypes: ['email', 'channel_thread'] })).toEqual(
      { rowTypes: ['EMAIL', 'CHANNEL_THREAD'] }
    );
  });

  it('asks the server for unread rows only when the scope is unread', () => {
    expect(
      encodeInboxScope({
        rowTypes: ALL_INBOX_ROW_TYPES,
        allKinds: true,
        unreadOnly: true,
      })
    ).toEqual({ rowTypes: [], unreadOnly: true });
  });
});

describe('encodeClearScope', () => {
  it('clears both access-request kinds without duplicating kinds or reordering ordinary rows', () => {
    expect(
      encodeClearScope({
        rowTypes: [
          'email',
          'access_requested',
          'task',
          'access_requested',
          'email',
        ],
        unreadOnly: true,
      })
    ).toEqual({
      rowTypes: [
        'EMAIL',
        'ACCESS_REQUESTED',
        'PASSWORD_ACCESS_REQUESTED',
        'TASK',
      ],
      unreadOnly: true,
    });
  });

  it('names every kind it takes, never an empty or missing list', () => {
    const every = encodeClearScope({ rowTypes: ALL_INBOX_ROW_TYPES });
    expect(every.rowTypes).toHaveLength(ALL_INBOX_ROW_TYPES.length);
    expect(every.rowTypes).not.toContain('CRM_EMAIL_SHARING_CHANGED');
    expect(
      encodeClearScope({ rowTypes: ALL_INBOX_ROW_TYPES, unreadOnly: true })
    ).toEqual({ rowTypes: every.rowTypes, unreadOnly: true });
  });

  it('names the chosen kinds', () => {
    expect(encodeClearScope({ rowTypes: ['email'] })).toEqual({
      rowTypes: ['EMAIL'],
    });
  });
});

describe('toInboxClear', () => {
  it('reads a clear as the server stores it', () => {
    expect(
      toInboxClear({
        clearId: 'clear-1',
        status: 'APPLYING',
        rowTypes: ['TASK', 'EMAIL'],
        unreadOnly: true,
        since: '2026-02-01T00:00:00+00:00',
        asOf: '2026-02-01T10:00:00+00:00',
        rowCount: 40,
        revision: 3,
      })
    ).toEqual({
      id: 'clear-1',
      status: 'applying',
      takes: {
        rowTypes: ['task', 'email'],
        unreadOnly: true,
        since: Date.parse('2026-02-01T00:00:00Z'),
      },
      asOf: Date.parse('2026-02-01T10:00:00Z'),
      rows: 40,
      revision: 3,
    });
  });
});

describe('toInboxGroup for a runtime', () => {
  it('lists an access request filed under a runtime as a row about it', () => {
    const group = toInboxGroup({
      groupId: 'harness:0198a4cc-e138-7670-a308-a6b766602712',
      sortAt: '2026-02-01T10:09:00Z',
      entity: {
        __typename: 'GraphqlSoupHarness',
        id: '0198a4cc-e138-7670-a308-a6b766602712',
        entityType: 'HARNESS',
        harnessName: 'render-box',
        ownerId: 'macro|viewer@example.com',
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
      },
      rows: [
        {
          id: 'harness:0198a4cc-e138-7670-a308-a6b766602712#access_requested:r-1',
          rowType: 'ACCESS_REQUESTED',
          alsoListedAs: [],
          revision: 'rev',
          latestAt: '2026-02-01T10:09:00Z',
          unseen: true,
          count: 1,
          actor: null,
          actions: [],
          notifications: [
            {
              id: 'n-1',
              eventType: 'entity_access_requested',
              entityType: 'HARNESS',
              targetEntityType: 'HARNESS',
              entityId: '0198a4cc-e138-7670-a308-a6b766602712',
              sent: false,
              state: 'UNSEEN',
              createdAt: '2026-02-01T10:09:00Z',
              viewedAt: null,
              updatedAt: '2026-02-01T10:09:00Z',
              senderId: 'macro|colleague@example.com',
              metadata: {
                __typename: 'GraphqlEntityAccessRequestedMetadata',
                entityAccessRequestedRequestId: 'r-1',
                entityAccessRequestedRevision: 1,
                entityAccessRequestedEntityName: 'render-box',
                entityAccessRequestedFileType: null,
                entityAccessRequestedAccessLevel: 'edit',
              },
            },
          ],
        },
      ],
    } as unknown as NotificationInboxEntryFieldsFragment);

    expect(group?.rows).toHaveLength(1);
    expect(group?.rows[0]).toMatchObject({
      type: 'access_requested',
      content: {
        entity: {
          type: 'harness',
          id: '0198a4cc-e138-7670-a308-a6b766602712',
          name: 'render-box',
          ownerId: 'macro|viewer@example.com',
        },
        notifications: [
          {
            entity_type: 'harness',
            notification_metadata: { tag: 'entity_access_requested' },
          },
        ],
      },
    });
  });
});

describe('toInboxGroup for a team', () => {
  it('lists a vault access request filed under the team as a row about it', () => {
    const group = toInboxGroup({
      groupId: 'team:0198a4cc-e138-7670-a308-a6b766602799',
      sortAt: '2026-02-01T10:09:00Z',
      entity: {
        __typename: 'GraphqlSoupTeam',
        id: '0198a4cc-e138-7670-a308-a6b766602799',
        entityType: 'TEAM',
        teamName: 'Synthetic team',
        ownerId: 'macro|viewer@example.com',
      },
      rows: [
        {
          id: 'team:0198a4cc-e138-7670-a308-a6b766602799#password_access_requested:request-1',
          rowType: 'ACCESS_REQUESTED',
          alsoListedAs: [],
          revision: 'rev',
          latestAt: '2026-02-01T10:09:00Z',
          unseen: true,
          count: 1,
          actor: null,
          actions: [],
          notifications: [
            {
              id: 'n-1',
              eventType: 'password_access_requested',
              entityType: 'TEAM',
              targetEntityType: 'TEAM',
              entityId: '0198a4cc-e138-7670-a308-a6b766602799',
              sent: false,
              state: 'UNSEEN',
              createdAt: '2026-02-01T10:09:00Z',
              viewedAt: null,
              updatedAt: '2026-02-01T10:09:00Z',
              senderId: 'macro|agent@example.com',
              metadata: {
                __typename: 'GraphqlPasswordAccessRequestedMetadata',
                passwordAccessRequestedRequestId: 'request-1',
                passwordAccessRequestedTeamId:
                  '0198a4cc-e138-7670-a308-a6b766602799',
                passwordAccessRequestedItemId: 'item-1',
                passwordAccessRequestedItemName: 'Synthetic login',
              },
            },
          ],
        },
      ],
    } as unknown as NotificationInboxEntryFieldsFragment);

    expect(group?.rows).toHaveLength(1);
    expect(group?.rows[0]).toMatchObject({
      type: 'access_requested',
      content: {
        entity: {
          type: 'team',
          id: '0198a4cc-e138-7670-a308-a6b766602799',
          name: 'Synthetic team',
          ownerId: 'macro|viewer@example.com',
        },
        notifications: [
          {
            entity_type: 'team',
            notification_metadata: { tag: 'password_access_requested' },
          },
        ],
      },
    });
  });
});

const ID = '0193b1ea-a542-7589-893b-2b4a509c1e76';

describe('parseInboxClearUpdate', () => {
  it('reads the clear a hint names, as an object or as JSON text', () => {
    const hint = { clearId: ID, status: 'applying', revision: 2 };
    expect(parseInboxClearUpdate(hint)).toBe(ID);
    expect(parseInboxClearUpdate(JSON.stringify(hint))).toBe(ID);
  });

  it('ignores what is not a hint', () => {
    expect(parseInboxClearUpdate({ clearId: 'everything' })).toBeUndefined();
    expect(parseInboxClearUpdate('not json')).toBeUndefined();
    expect(parseInboxClearUpdate(null)).toBeUndefined();
  });
});

it('retains who joined and how when a team join arrives through the inbox feed', () => {
  const teamId = '019a0000-0000-7000-8000-0000000000aa';
  const time = '2026-11-25T00:00:00Z';
  const group = toInboxGroup({
    groupId: 'team-joined',
    sortAt: time,
    entity: {
      __typename: 'GraphqlSoupTeam',
      entityType: 'TEAM',
      id: teamId,
      teamName: 'Example team',
      ownerId: 'macro|owner@example.com',
      displayName: null,
      cacheProjection: null,
      frecencyScore: null,
      isFavorited: false,
    },
    rows: [
      {
        id: 'team-joined-row',
        rowType: 'TEAM_MEMBER_JOINED',
        alsoListedAs: [],
        threadId: null,
        latestAt: time,
        revision: 'revision',
        unseen: true,
        count: 1,
        actor: null,
        actions: [{ kind: 'OPEN', url: null, targetId: null }],
        notifications: [
          {
            __typename: 'GraphqlNotification',
            id: 'team-joined-notification',
            eventType: 'team_member_joined',
            createdAt: time,
            updatedAt: time,
            viewedAt: null,
            senderId: null,
            entityId: teamId,
            entityType: 'TEAM',
            targetEntityType: 'TEAM',
            sent: true,
            state: 'UNSEEN',
            metadata: {
              __typename: 'GraphqlTeamMemberJoinedMetadata',
              teamMemberJoinedTeamId: teamId,
              teamMemberJoinedTeamName: 'Example team',
              teamMemberJoinedMemberId: 'macro|member@example.com',
              teamMemberJoinedMemberName: null,
              teamMemberJoinedJoinMethod: 'DOMAIN_AUTO_JOIN',
            },
          },
        ],
      },
    ],
  });

  const row = group?.rows[0];
  if (!row || row.type === 'other')
    throw new Error('Expected a known team-join inbox row');
  expect(encodeClearScope({ rowTypes: [row.type] })).toEqual({
    rowTypes: ['TEAM_MEMBER_JOINED'],
  });
  expect(
    describeInboxCard(row, {
      senderName: () => undefined,
      userName: () => undefined,
    })
  ).toEqual({
    who: 'member@example.com joined',
    what: 'Example team',
    body: 'Joined automatically by email domain',
  });
});

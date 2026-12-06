import { canMarkNotDone } from '@app/features/next-soup/actions/can-mark-not-done';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import fc from 'fast-check';
import { describe, expect, it, vi } from 'vitest';
import {
  graphqlSoupEntity,
  graphqlSoupRecordListed,
  graphqlSoupRecordProperties,
} from './soup-entity';
import { fragmentRecordArbitraries } from './soup-record-arbitrary';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => `default ${String(block)}`,
  itemToSafeName: (item: { name?: string }) => item.name,
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

const TIME = '2026-09-11T00:00:00Z';

/**
 * A generated record of one type, as `fragment` selects it, with the fields a
 * case sets, that maps without throwing.
 */
function record(
  typename: GraphqlSoupItem['__typename'],
  fields: Record<string, unknown>,
  fragment = 'SoupItemFields'
): GraphqlSoupItem {
  const records = fragmentRecordArbitraries(fragment).get(typename);
  if (!records) throw new Error(`the fragment selects ${typename}`);
  for (const raw of fc.sample(records, { numRuns: 100, seed: 12_406 })) {
    const candidate = {
      ...(raw as object),
      notifications: [],
      ...fields,
    } as unknown as GraphqlSoupItem;
    try {
      if (graphqlSoupEntity(candidate, { includeHidden: true }))
        return candidate;
    } catch {
      // Generated values a field mapper rejects; try the next sample.
    }
  }
  throw new Error(`a generated ${typename} maps`);
}

function entity(record: GraphqlSoupItem) {
  const mapped = graphqlSoupEntity(record);
  if (!mapped) throw new Error('the record maps');
  return mapped;
}

it('preserves channel team identity for section assignment checks', () => {
  const channel = record('GraphqlSoupChannel', {
    channelType: 'TEAM',
    channelTeamId: 'team',
  });
  expect(entity(channel)).toMatchObject({
    type: 'channel',
    channelType: 'team',
    teamId: 'team',
  });
});

describe('email soup entities', () => {
  const email = (fields: Record<string, unknown>) =>
    record('GraphqlSoupEmailThread', {
      attachments: [],
      inboxVisible: true,
      isImportant: false,
      isSignal: false,
      ...fields,
    });

  it.each([true, false])(
    'preserves server Signal membership (%s) for Home activity',
    (isSignal) => {
      expect(entity(email({ isSignal, isImportant: !isSignal }))).toMatchObject(
        { type: 'email', isSignal, isImportant: !isSignal }
      );
    }
  );

  it.each([
    ['no attachments', [], false],
    [
      'an attached PDF',
      [{ filename: 'contract.pdf', mimeType: 'application/pdf' }],
      true,
    ],
    [
      'a PDF that carries a Content-ID',
      [
        {
          filename: 'contract.pdf',
          mimeType: 'application/pdf',
          contentId: '<contract@outlook>',
        },
      ],
      true,
    ],
    [
      'an attached photo',
      [{ filename: 'photo.jpg', mimeType: 'image/jpeg' }],
      true,
    ],
    [
      'only an inline signature logo',
      [
        {
          filename: 'logo.png',
          mimeType: 'image/png',
          contentId: '<logo@signature>',
        },
      ],
      false,
    ],
    [
      'only a calendar invite',
      [{ filename: 'invite.ics', mimeType: 'text/calendar' }],
      false,
    ],
    [
      'an inline logo alongside a spreadsheet',
      [
        {
          filename: 'logo.png',
          mimeType: 'image/png',
          contentId: '<logo@signature>',
        },
        {
          filename: 'budget.xlsx',
          mimeType:
            'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
        },
      ],
      true,
    ],
  ])('flags a file attachment for %s', (_case, files, hasFileAttachment) => {
    const attachments = files.map((file, index) => ({
      __typename: 'GraphqlSoupEmailAttachment',
      id: `attachment-${index}`,
      sizeBytes: null,
      contentId: null,
      ...file,
    }));
    expect(entity(email({ attachments }))).toMatchObject({
      type: 'email',
      hasFileAttachment,
    });
  });

  it.each([
    [false, false],
    [true, true],
  ])(
    'an archived row with received mail %s offers Mark not done: %s',
    (hasReceivedMail, offered) => {
      const mapped = entity(
        email({ inboxVisible: false, hasReceivedMail, isRead: true })
      );
      expect(mapped).toMatchObject({ type: 'email', done: true });
      expect(canMarkNotDone(mapped)).toBe(offered);
    }
  );
});

describe('initiative soup entities', () => {
  it('keeps projects separate from folders and backing description documents', () => {
    const initiative = record('GraphqlSoupInitiative', {
      id: 'initiative',
      displayName: 'Launch',
      properties: [],
    });
    expect(
      graphqlSoupRecordListed(initiative, {
        showSupportedForeignEntities: false,
      })
    ).toBe(true);
    expect(entity(initiative)).toMatchObject({
      type: 'initiative',
      id: 'initiative',
      name: 'Launch',
      properties: [],
    });
  });
});

describe('chat soup entities', () => {
  it.each(['openai/gpt-5.6', 'anthropic/claude-sonnet-5', null])(
    'preserves an optional saved model (%s)',
    (model) => {
      const chat = record('GraphqlSoupChat', {
        id: 'chat-model',
        model,
        isFavorited: false,
      });
      expect(entity(chat)).toMatchObject({
        type: 'chat',
        id: 'chat-model',
        model,
        isFavorited: false,
      });
    }
  );
});

describe('document soup entities', () => {
  const document = (id: string, subType: unknown) =>
    record('GraphqlSoupDocument', {
      id,
      documentName: 'Same title',
      fileType: 'md',
      subType,
      taskDependencies: null,
      createdAt: TIME,
      updatedAt: TIME,
    });

  it('excludes backing descriptions from lists while keeping direct document materialization', () => {
    const description = document('description', {
      __typename: 'GraphqlInitiativeDescriptionSubType',
    });
    const records = [
      description,
      document('note', null),
      document('task', {
        __typename: 'GraphqlTaskSubType',
        isCompleted: false,
      }),
      record('GraphqlSoupProject', { id: 'folder' }),
    ];
    expect(
      records
        .filter((record) =>
          graphqlSoupRecordListed(record, {
            showSupportedForeignEntities: false,
          })
        )
        .map((record) => record.id)
    ).toEqual(['note', 'task', 'folder']);
    expect(graphqlSoupEntity(description)).toBeUndefined();
    expect(
      graphqlSoupEntity(description, { includeHidden: true })
    ).toMatchObject({ id: 'description', type: 'document' });
  });

  it('projects dependency properties, completion, and blocker state from the live record', () => {
    const baseProperty = {
      id: 'old-status',
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
      displayName: 'Status',
      dataType: 'SELECT',
      isMultiSelect: false,
      specificEntityType: null,
      isSystem: true,
      isMetadata: false,
      value: {
        __typename: 'GraphqlSelectOptionPropertyValue',
        optionIds: ['old-status'],
      },
    };
    const task = document('task-with-dependencies', {
      __typename: 'GraphqlTaskSubType',
      isCompleted: false,
    });
    const withDependencies = {
      ...task,
      properties: [baseProperty],
      taskDependencies: {
        __typename: 'GraphqlTaskDependencyState',
        id: 'task-with-dependencies',
        isBlocked: true,
        completionPolicyEnabled: false,
        visibleBlockerIds: ['visible-blocker'],
        openBlockerIds: ['open-blocker'],
        properties: [
          {
            ...baseProperty,
            id: 'new-status',
            value: {
              ...baseProperty.value,
              optionIds: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
            },
          },
        ],
      },
    } as GraphqlSoupItem;
    const mapped = entity(withDependencies);
    expect(mapped).toMatchObject({
      type: 'document',
      subType: { type: 'task', is_completed: true },
      isBlocked: true,
      openBlockerIds: ['open-blocker'],
      properties: [
        {
          id: 'new-status',
          value: {
            type: 'SelectOption',
            value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
          },
        },
      ],
    });
    expect(graphqlSoupRecordProperties(withDependencies)).toMatchObject([
      { id: 'new-status' },
    ]);
    expect(graphqlSoupRecordProperties(withDependencies)).toHaveLength(1);
  });

  it('treats missing status in authoritative dependency state as incomplete', () => {
    const task = document('task-without-status', {
      __typename: 'GraphqlTaskSubType',
      isCompleted: true,
    });
    const mapped = entity({
      ...task,
      taskDependencies: {
        __typename: 'GraphqlTaskDependencyState',
        id: task.id,
        isBlocked: false,
        completionPolicyEnabled: false,
        visibleBlockerIds: [],
        openBlockerIds: [],
        properties: [],
      },
    } as GraphqlSoupItem);
    expect(mapped).toMatchObject({
      subType: { type: 'task', is_completed: false },
      isBlocked: false,
      openBlockerIds: [],
    });
  });

  it.each([
    [
      { __typename: 'GraphqlTaskSubType', isCompleted: true },
      { type: 'task', is_completed: true },
    ],
    [{ __typename: 'GraphqlSkillSubType' }, { type: 'skill' }],
    [{ __typename: 'GraphqlInitiativeDescriptionSubType' }, undefined],
  ] as const)(
    'maps the wire sub type %j to the app sub type %j',
    (subType, expected) => {
      expect(
        graphqlSoupEntity(document('doc-sub-type', subType), {
          includeHidden: true,
        })
      ).toMatchObject({
        type: 'document',
        id: 'doc-sub-type',
        subType: expected,
      });
    }
  );
});

describe('unknown soup entities', () => {
  it('maps a type from a newer server to no entity instead of throwing', () => {
    const fromNewerServer = JSON.parse(
      '{"__typename":"GraphqlSoupWhiteboard","id":"board","notifications":[]}'
    ) as GraphqlSoupItem;
    expect(graphqlSoupEntity(fromNewerServer)).toBeUndefined();
  });
});

describe('agent session soup entities', () => {
  it('retains session identity, timestamps and ranking without a project', () => {
    const session = record('GraphqlSoupAgentSession', {
      id: 'session',
      sessionName: 'Fix mentions',
      frecencyScore: 8,
      harness: 'cursor',
      repoUrl: 'https://github.com/example/repo',
      pullRequestState: 'OPEN',
      archivedBy: null,
      archivedAt: null,
      createdAt: '2026-01-01',
      updatedAt: '2026-01-02',
      viewedAt: '2026-01-03',
    });
    const mapped = entity(session);
    expect(mapped).toMatchObject({
      type: 'agent_session',
      id: 'session',
      name: 'Fix mentions',
      harness: 'cursor',
      repoUrl: 'https://github.com/example/repo',
      pullRequestState: 'open',
      archivedBy: null,
      createdAt: '2026-01-01',
      updatedAt: '2026-01-02',
      viewedAt: '2026-01-03',
      frecencyScore: 8,
    });
    expect(mapped).not.toHaveProperty('projectId');
  });
});

describe('email thread sort keys', () => {
  const thread = (fields: Record<string, unknown> = {}) =>
    record('GraphqlSoupEmailThread', {
      updatedAt: '2026-10-07T00:00:00+00:00',
      latestInboundMessageTs: '2026-09-28T19:32:00+00:00',
      reminderReturnedAt: '2026-10-06T21:14:00+00:00',
      latestOutboundMessageTs: '2026-09-29T08:00:00+00:00',
      latestNonSpamMessageTs: '2026-09-29T08:00:00+00:00',
      ...fields,
    });

  it.each([
    ['INBOX', '2026-10-06T21:14:00+00:00'],
    [undefined, '2026-10-06T21:14:00+00:00'],
    ['SENT', '2026-09-29T08:00:00+00:00'],
    ['ALL', '2026-09-29T08:00:00+00:00'],
    ['DRAFTS', '2026-09-29T08:00:00+00:00'],
  ] as const)('dates a thread by the %s view key', (emailView, expected) => {
    expect(graphqlSoupEntity(thread(), { emailView })).toMatchObject({
      sortTs: expected,
    });
  });

  it("shows a folder page's own message and date, not the shared fields", () => {
    const folderRow = thread({
      emailName: 'Kept in the inbox',
      snippet: 'Inbox reply',
      senderName: 'Hal',
      pagePreview: {
        sortTs: '2026-09-27T10:00:00+00:00',
        subject: 'Trashed',
        snippet: 'Trashed original',
        isDraft: false,
        senderEmail: 'grace@example.com',
        senderName: 'Grace',
        senderPhotoUrl: null,
      },
    });
    expect(graphqlSoupEntity(folderRow, { emailView: 'TRASH' })).toMatchObject({
      name: 'Trashed',
      snippet: 'Trashed original',
      senderName: 'Grace',
      senderEmail: 'grace@example.com',
      sortTs: '2026-09-27T10:00:00+00:00',
    });
  });

  it('falls back to the thread update time when the view has no key', () => {
    const bare = thread({
      latestInboundMessageTs: null,
      reminderReturnedAt: null,
      latestOutboundMessageTs: null,
      latestNonSpamMessageTs: null,
    });
    for (const emailView of ['INBOX', 'SENT'] as const)
      expect(graphqlSoupEntity(bare, { emailView })).toMatchObject({
        sortTs: '2026-10-07T00:00:00+00:00',
      });
  });
});

it('keeps whether a date property has its time of day set', () => {
  const property = (id: string, dateValue: string, dateHasTime: boolean) => ({
    id,
    propertyDefinitionId: id,
    displayName: id,
    dataType: 'DATE',
    isMultiSelect: false,
    specificEntityType: null,
    isSystem: true,
    isMetadata: false,
    value: {
      __typename: 'GraphqlDatePropertyValue',
      dateValue,
      dateHasTime,
    },
  });
  const mapped = entity(
    record('GraphqlSoupInitiative', {
      properties: [
        property('start', '2026-09-28T14:30:00Z', true),
        property('due', '2026-09-30T00:00:00Z', false),
      ],
    })
  );
  expect(mapped).toMatchObject({
    properties: [
      {
        value: { type: 'Date', value: '2026-09-28T14:30:00Z', has_time: true },
      },
      { value: { type: 'Date', value: '2026-09-30T00:00:00Z' } },
    ],
  });
  if (mapped.type !== 'initiative') throw new Error('expected an initiative');
  expect(mapped.properties?.[1]?.value).not.toHaveProperty('has_time');
});

it('maps agent sessions without discarding persona, favorites or notifications', () => {
  const mapped = entity(
    record('GraphqlSoupAgentSession', {
      archivedBy: 'PULL_REQUEST_MERGED',
      archivedAt: '2026-01-03T00:00:00Z',
      bot: { id: 'bot', name: 'Ada', avatarUrl: null },
      source: 'ROUTINE',
      visibility: 'UNLISTED',
      status: 'acp_ready',
      turnState: 'idle',
      isFavorited: true,
      frecencyScore: 5,
    })
  );
  expect(mapped).toMatchObject({
    type: 'agent_session',
    isFavorited: true,
    frecencyScore: 5,
    archivedBy: 'pull_request_merged',
    archivedAt: '2026-01-03T00:00:00Z',
    bot: { name: 'Ada' },
    source: 'routine',
    visibility: 'unlisted',
    status: 'acp_ready',
    turnState: 'idle',
    notifications: [],
  });
});

it('maps the unread and mention aliases without pretending either is the full notification edge', () => {
  const channel = record(
    'GraphqlSoupChannel',
    {
      notifications: undefined,
      unreadNotifications: [
        { id: 'one', state: 'UNSEEN', createdAt: '2026-01-01' },
      ],
      unreadMentions: [{ id: 'mention', state: 'UNSEEN' }],
    },
    'ChannelListItemFields'
  );
  const mapped = entity(channel);
  expect(mapped).toMatchObject({
    type: 'channel',
    unreadNotifications: [
      { id: 'one', state: 'unseen', createdAt: '2026-01-01' },
    ],
    unreadMentions: [{ id: 'mention', state: 'unseen' }],
  });
  expect(Reflect.get(mapped, 'notifications')).toBeUndefined();
});

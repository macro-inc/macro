import type { ChannelEntity } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: (...buckets: string[]) => ({
      items: () =>
        [
          { bucket: 'channel', data: { id: 'launch', name: 'Launch' } },
          { bucket: 'dm', data: { id: 'ana', name: 'Ana Lima' } },
        ].filter((item) => buckets.includes(item.bucket)),
    }),
  }),
}));
vi.mock('@queries/contacts/recipient-source', () => ({
  useContactRecipientSource: () => ({ items: () => [] }),
}));
vi.mock('@queries/email/mail-accounts', () => ({
  useMailAccountsQuery: () => ({}),
}));
vi.mock('@queries/agents/agents', () => ({ useAgentsQuery: () => ({}) }));
vi.mock('@queries/gate', () => ({ queryReadyGate: () => false }));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
}));
vi.mock('@queries/team/teams', () => ({ useCurrentTeamQuery: () => ({}) }));
vi.mock('@app/lib/i18n', () => ({
  formatLocale: () => 'en',
  t: (key: string, values?: Record<string, unknown>) =>
    values ? `${key} ${JSON.stringify(values)}` : key,
}));
vi.mock('./tag-filter-state', () => ({
  createTagOptions: () => ({ options: () => [] }),
}));

const {
  createSearchOperatorValues,
  createSearchPeopleValues,
  operatorChannels,
  ownInboxAddresses,
} = await import('./search-operator-values');

describe('createSearchOperatorValues', () => {
  it('offers DMs by the names they show, beside channels', () => {
    createRoot((dispose) => {
      const values = createSearchOperatorValues(() => undefined);
      expect(values().channels).toEqual([
        { id: 'launch', name: 'Launch' },
        { id: 'ana', name: 'Ana Lima' },
      ]);
      dispose();
    });
  });
});

describe('ownInboxAddresses', () => {
  it('lists the inboxes the viewer owns, not those shared with them', () => {
    const links = [
      {
        email_address: 'viewer@example.com',
        macro_id: 'macro|viewer@example.com',
      },
      {
        email_address: 'work@example.com',
        macro_id: 'macro|Viewer@example.com',
      },
      {
        email_address: 'shared@example.com',
        macro_id: 'macro|sharer@example.com',
      },
    ];
    expect(ownInboxAddresses(links, 'macro|viewer@example.com')).toEqual([
      'viewer@example.com',
      'work@example.com',
    ]);
    expect(ownInboxAddresses(links, undefined)).toEqual([]);
  });
});

describe('createSearchPeopleValues', () => {
  it('offers the people a field lists for what is typed, and nothing else', () => {
    createRoot((dispose) => {
      const [typed, setTyped] = createSignal<string | undefined>(undefined);
      const listed = vi.fn((text: string) =>
        text === 'ana'
          ? [
              {
                id: 'macro|ana@example.com',
                email: 'ana@example.com',
                name: 'Ana Lima',
              },
            ]
          : []
      );
      const values = createSearchPeopleValues(typed, listed);
      expect(values().people, 'no person being typed').toEqual([]);
      expect(listed).not.toHaveBeenCalled();
      setTyped('ana');
      expect(values()).toEqual({
        people: [
          {
            id: 'macro|ana@example.com',
            email: 'ana@example.com',
            name: 'Ana Lima',
          },
        ],
        tags: [],
        inboxes: [],
        ownInboxes: [],
        channels: [],
      });
      setTyped('zed');
      expect(values().people).toEqual([]);
      dispose();
    });
  });
});

const channel = (fields: Partial<ChannelEntity>): ChannelEntity =>
  ({
    type: 'channel',
    id: fields.id ?? 'c',
    name: 'Macronaught',
    channelType: 'private',
    ownerId: 'macro|viewer@example.com',
    ...fields,
  }) as ChannelEntity;

describe('operatorChannels', () => {
  it('tells channels of one name apart by their other members or team', () => {
    const channels = operatorChannels(
      [
        channel({
          id: 'dm',
          channelType: 'direct_message',
          participantIds: ['macro|viewer@example.com', 'macro|leo@example.com'],
        }),
        channel({
          id: 'group',
          participantIds: [
            'macro|viewer@example.com',
            'macro|ana@example.com',
            'macro|bo@example.com',
            'macro|cy@example.com',
          ],
        }),
        channel({ id: 'team', channelType: 'team', teamId: 't1' }),
        channel({ id: 'other', name: 'Launch' }),
      ],
      'macro|viewer@example.com',
      'Acme'
    );
    expect(channels).toEqual([
      {
        id: 'dm',
        name: 'Macronaught',
        detail: 'leo@example.com',
        memberAddresses: ['leo@example.com'],
      },
      {
        id: 'group',
        name: 'Macronaught',
        detail:
          'searchOperators.channelMembers {"names":"ana@example.com, bo@example.com","count":1}',
        memberAddresses: [
          'ana@example.com',
          'bo@example.com',
          'cy@example.com',
        ],
      },
      { id: 'team', name: 'Macronaught', detail: 'Acme' },
      { id: 'other', name: 'Launch' },
    ]);
  });
});

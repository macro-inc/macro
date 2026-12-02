import type { ChannelEntity } from '@entity';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import { describe, expect, it } from 'vitest';
import {
  buildChannelRailRows,
  buildChannelSectionRows,
} from './build-channel-rail-rows';
import {
  buildChannelSectionRows as buildSectionedChannelRows,
  buildChannelRailRows as buildSectionedRailRows,
  getChannelRailPaginationScope,
  groupChannelRailSections,
  orderChannelRailSections,
} from './next/build-channel-rail-rows';

function channel(
  id: string,
  name = id,
  channelType: ChannelEntity['channelType'] = 'team'
): ChannelEntity {
  return {
    id,
    name,
    type: 'channel',
    ownerId: 'alice',
    channelType,
  };
}

function label(
  id: string,
  name: string,
  channelIds: string[],
  sortOrder = 0
): ChannelLabel {
  return {
    id,
    teamId: 'team',
    name,
    sortOrder,
    channelIds,
    channelCount: channelIds.length,
    createdAt: '2026-09-18T00:00:00Z',
    updatedAt: '2026-09-18T00:00:00Z',
  };
}

const zeta = channel('zeta', 'zeta-support');
const acme = channel('acme', 'acme-support');
const globex = channel('globex', 'Globex-support');
const deals = channel('deals', 'deal-desk');
const hidden = channel('hidden', 'not-mine');

const byId = new Map([zeta, acme, globex, deals].map((c) => [c.id, c]));

describe('buildChannelSectionRows', () => {
  it('lists labels in team order with their channels A→Z, then the plain list in source order', () => {
    const rows = buildChannelSectionRows({
      labels: [
        label('l1', 'Enterprise', ['zeta', 'globex', 'acme'], 0),
        label('l2', 'Onboarding', ['deals'], 1),
      ],
      // Source order is by activity; labelled channels must not repeat below.
      channels: [deals, zeta, acme],
      channelsById: byId,
      isLabelOpen: () => true,
    });

    expect(
      rows.map((row) =>
        row.kind === 'label'
          ? `label:${row.label.name}`
          : `${row.labelId ?? '-'}:${row.channel.id}`
      )
    ).toEqual([
      'label:Enterprise',
      'l1:acme',
      'l1:globex',
      'l1:zeta',
      'label:Onboarding',
      'l2:deals',
    ]);
  });

  it('keeps unlabelled channels below the labels in source order', () => {
    const rows = buildChannelSectionRows({
      labels: [label('l1', 'Enterprise', ['acme'])],
      channels: [deals, zeta, acme],
      channelsById: byId,
      isLabelOpen: () => true,
    });

    expect(
      rows.map((row) => (row.kind === 'label' ? 'L' : row.channel.id))
    ).toEqual(['L', 'acme', 'deals', 'zeta']);
  });

  it('hides a collapsed label’s channels but keeps its heading', () => {
    const rows = buildChannelSectionRows({
      labels: [label('l1', 'Enterprise', ['acme', 'zeta'])],
      channels: [deals],
      channelsById: byId,
      isLabelOpen: () => false,
    });

    expect(rows).toEqual([
      { kind: 'label', label: expect.objectContaining({ id: 'l1' }) },
      { kind: 'conversation', channel: deals },
    ]);
  });

  it('keeps empty labels and labels with no visible channels as drop targets', () => {
    const rows = buildChannelSectionRows({
      labels: [
        label('empty', 'Empty', []),
        label('l1', 'Theirs', ['hidden']),
        label('l2', 'Mine', ['acme']),
      ],
      channels: [acme],
      channelsById: byId,
      isLabelOpen: () => true,
    });

    expect(
      rows.map((row) => (row.kind === 'label' ? row.label.id : 'c'))
    ).toEqual(['empty', 'l1', 'l2', 'c']);
    expect(
      rows.some((row) => row.kind === 'conversation' && row.channel === hidden)
    ).toBe(false);
  });

  it.each([true, false])(
    'excludes non-team channels from team sections when labels are open=%s',
    (isOpen) => {
      const publicChannel = channel('public', 'Public', 'public');
      const privateChannel = channel('private', 'Private', 'private');
      const channels = [publicChannel, privateChannel, acme];
      const rows = buildChannelSectionRows({
        labels: [
          label(
            'manual',
            'Manual',
            channels.map((channel) => channel.id)
          ),
          {
            ...label(
              'smart',
              'Smart',
              channels.map((channel) => channel.id)
            ),
            rule: { attribute: 'name', contains: 'support' },
          },
        ],
        channels,
        channelsById: new Map(channels.map((channel) => [channel.id, channel])),
        isLabelOpen: () => isOpen,
      });

      expect(
        rows.filter((row) => row.kind === 'conversation' && !row.labelId)
      ).toEqual([]);
      expect(
        rows.filter((row) => row.kind === 'conversation' && row.labelId)
      ).toEqual(
        isOpen
          ? [
              { kind: 'conversation', channel: acme, labelId: 'manual' },
              { kind: 'conversation', channel: acme, labelId: 'smart' },
            ]
          : []
      );
    }
  );
});

describe('buildChannelRailRows', () => {
  const expanded = {
    favorites: true,
    team_channels: true,
    channels: true,
    direct_messages: true,
  };

  it('lists channels once in their section and source order', () => {
    const rows = buildChannelRailRows(
      'browse',
      expanded,
      {
        favorites: [],
        team_channels: [acme, zeta],
        channels: [],
        direct_messages: [],
        recents: [],
        threads: [],
      },
      buildChannelSectionRows({
        labels: [],
        channels: [acme, zeta],
        channelsById: byId,
        isLabelOpen: () => true,
      })
    );

    expect(rows.map((row) => row.id)).toEqual([
      'section:team_channels',
      'channel:acme',
      'channel:zeta',
      'section:channels',
      'section:direct_messages',
    ]);
  });

  it('orders Team channels, Channels, then DMs, with labels only under Team channels', () => {
    const privateChannel = channel('private', 'private', 'private');
    const dm = channel('dm', 'Bob', 'direct_message');
    const rows = buildChannelRailRows(
      'browse',
      expanded,
      {
        favorites: [],
        team_channels: [deals],
        channels: [privateChannel],
        direct_messages: [dm],
        recents: [],
        threads: [],
      },
      buildChannelSectionRows({
        labels: [label('l1', 'Enterprise', ['acme'])],
        channels: [deals],
        channelsById: byId,
        isLabelOpen: () => true,
      })
    );

    expect(rows.map((row) => row.id)).toEqual([
      'section:team_channels',
      'label:l1',
      'channel:acme:label:l1',
      'channel:deals',
      'section:channels',
      'channel:private',
      'section:direct_messages',
      'channel:dm',
    ]);
    expect(rows[5]).toMatchObject({
      group: 'channels',
      scope: 'channels',
      localIndex: 0,
    });
  });

  it('collapses each section on its own', () => {
    const privateChannel = channel('private', 'private', 'private');
    const rows = buildChannelRailRows(
      'browse',
      { ...expanded, team_channels: false },
      {
        favorites: [],
        team_channels: [deals],
        channels: [privateChannel],
        direct_messages: [],
        recents: [],
        threads: [],
      },
      buildChannelSectionRows({
        labels: [],
        channels: [deals],
        channelsById: byId,
        isLabelOpen: () => true,
      })
    );

    expect(rows.map((row) => row.id)).toEqual([
      'section:team_channels',
      'section:channels',
      'channel:private',
      'section:direct_messages',
    ]);
  });

  it('gives label headings and nested channels indexes into the rendered section', () => {
    const sectionRows = buildChannelSectionRows({
      labels: [label('l1', 'Enterprise', ['acme'])],
      channels: [deals],
      channelsById: byId,
      isLabelOpen: () => true,
    });
    const rows = buildChannelRailRows(
      'browse',
      expanded,
      {
        favorites: [],
        team_channels: [deals],
        channels: [],
        direct_messages: [],
        recents: [],
        threads: [],
      },
      sectionRows
    );

    expect(rows.slice(1, 4)).toEqual([
      expect.objectContaining({ kind: 'label', id: 'label:l1', localIndex: 0 }),
      expect.objectContaining({
        kind: 'conversation',
        id: 'channel:acme:label:l1',
        localIndex: 1,
        labelId: 'l1',
        scope: 'team_channels',
      }),
      expect.objectContaining({
        kind: 'conversation',
        id: 'channel:deals',
        localIndex: 2,
        labelId: undefined,
      }),
    ]);
  });

  it('leaves the recent tab as a flat list', () => {
    const rows = buildChannelRailRows(
      'recents',
      expanded,
      {
        favorites: [],
        team_channels: [acme],
        channels: [],
        direct_messages: [],
        recents: [zeta, acme],
        threads: [],
      },
      []
    );
    expect(rows.map((row) => row.id)).toEqual(['channel:zeta', 'channel:acme']);
  });

  it('puts All threads above one mixed list of channels and DMs', () => {
    const dm = channel('dm', 'Bob', 'direct_message');
    const rows = buildChannelRailRows(
      'threads',
      expanded,
      {
        favorites: [],
        team_channels: [acme],
        channels: [],
        direct_messages: [],
        recents: [],
        threads: [dm, acme],
      },
      []
    );
    expect(rows.map((row) => row.id)).toEqual([
      'all-threads',
      'channel:dm',
      'channel:acme',
    ]);
    expect(rows[1]).toMatchObject({ scope: 'threads', localIndex: 0 });
  });
});

it('renders a channel in every matching smart tag with unique navigation IDs, excluding it from ungrouped even when collapsed', () => {
  const labels = [
    {
      ...label('smart-1', 'Support', ['acme', 'zeta']),
      rule: { attribute: 'name' as const, contains: 'support' },
    },
    {
      ...label('smart-2', 'Acme', ['acme']),
      rule: { attribute: 'name' as const, contains: 'acme' },
    },
    label('manual', 'Manual', ['acme']),
  ];
  const sections = buildChannelSectionRows({
    labels,
    channels: [acme, zeta, deals],
    channelsById: byId,
    isLabelOpen: () => true,
  });
  expect(
    sections.filter(
      (row) => row.kind === 'conversation' && row.channel.id === 'acme'
    )
  ).toHaveLength(3);
  expect(
    sections
      .filter((row) => row.kind === 'conversation' && !row.labelId)
      .map((row) => row.kind === 'conversation' && row.channel.id)
  ).toEqual(['deals']);
  const rows = buildChannelRailRows(
    'browse',
    {
      favorites: true,
      team_channels: true,
      channels: true,
      direct_messages: true,
    },
    {
      favorites: [],
      team_channels: [acme, zeta, deals],
      channels: [],
      direct_messages: [],
      recents: [],
      threads: [],
    },
    sections
  );
  expect(new Set(rows.map((row) => row.id)).size).toBe(rows.length);
  expect(
    rows
      .filter((row) => row.kind === 'conversation' && row.channel.id === 'acme')
      .map((row) => row.id)
  ).toEqual([
    'channel:acme:label:smart-1',
    'channel:acme:label:smart-2',
    'channel:acme:label:manual',
  ]);
  const collapsed = buildChannelSectionRows({
    labels,
    channels: [acme, zeta, deals],
    channelsById: byId,
    isLabelOpen: () => false,
  });
  expect(collapsed.filter((row) => row.kind === 'conversation')).toEqual([
    { kind: 'conversation', channel: deals },
  ]);
});

it('keeps saved favorite order unless an automatic sort is selected', () => {
  const items: Parameters<typeof buildSectionedRailRows>[2] = {
    favorites: [zeta, deals].map((item, sortOrder) => ({
      entityId: item.id,
      entityType: 'channel',
      sortOrder,
      createdAt: '2026-01-01',
    })),
    team_channels: [],
    channels: [],
    direct_messages: [],
    recents: [],
    threads: [],
  };
  const expanded = {
    favorites: true,
    team_channels: false,
    channels: false,
    direct_messages: false,
  };
  const rows = (sort?: 'manual' | 'name') =>
    buildSectionedRailRows('browse', expanded, items, [], {
      preferences: { favorites: { sort } },
      channelById: (id) => byId.get(id),
      unreadChannelIds: new Set(),
    }).flatMap((row) =>
      row.kind === 'favorite' ? [row.favorite.entityId] : []
    );
  expect(rows()).toEqual(['zeta', 'deals']);
  expect(rows('manual')).toEqual(['zeta', 'deals']);
  expect(rows('name')).toEqual(['deals', 'zeta']);
});

it('keeps overlapping section members and loading rows in their own scroll regions', () => {
  const labels = [
    label('first', 'First', ['acme']),
    label('second', 'Second', ['acme']),
  ];
  const sections = buildChannelSectionRows({
    labels,
    channels: [acme],
    channelsById: byId,
    isLabelOpen: (id) => id === 'first',
  });
  const rows = buildSectionedRailRows(
    'browse',
    {
      favorites: false,
      team_channels: true,
      channels: true,
      direct_messages: true,
    },
    {
      favorites: [],
      team_channels: [acme],
      channels: [],
      direct_messages: [deals],
      recents: [],
      threads: [],
    },
    sections,
    {
      preferences: {},
      channelById: (id) => byId.get(id),
      unreadChannelIds: new Set(),
      referenceStatuses: { 'label:first': 'loading' },
    }
  );
  const grouped = groupChannelRailSections(rows);
  expect([...grouped.keys()]).toEqual([
    'favorites',
    'direct_messages',
    'team_channels',
    'label:first',
    'label:second',
  ]);
  expect(grouped.get('label:first')?.rows.map((row) => row.id)).toEqual([
    'channel:acme:label:first',
    'reference-status:label:first',
  ]);
  expect(grouped.get('label:second')?.rows).toEqual([]);
  expect(grouped.get('direct_messages')?.rows.map((row) => row.id)).toEqual([
    'channel:deals',
    'status:direct_messages',
  ]);
  expect(grouped.get('team_channels')?.rows.map((row) => row.id)).toEqual([
    'channel:acme',
    'status:team_channels',
  ]);
  expect(
    rows.filter((row) => row.kind === 'conversation').map((row) => row.id)
  ).toEqual(['channel:deals', 'channel:acme', 'channel:acme:label:first']);
});

it.each([true, false])(
  'keeps assigned team channels in the built-in section when custom sections are open=%s',
  (open) => {
    const labels: ChannelLabel[] = [
      label('manual', 'Manual', ['acme']),
      {
        ...label('smart', 'Smart', ['zeta']),
        rule: { attribute: 'name', contains: 'support' },
      },
    ];
    const sections = buildSectionedChannelRows({
      labels,
      channels: [acme, zeta, deals],
      channelsById: byId,
      isLabelOpen: () => open,
    });
    const rows = buildSectionedRailRows(
      'browse',
      {
        favorites: true,
        direct_messages: true,
        team_channels: true,
        channels: true,
      },
      {
        favorites: [],
        direct_messages: [],
        team_channels: [acme, zeta, deals],
        channels: [],
        recents: [],
        threads: [],
      },
      sections
    );
    const grouped = groupChannelRailSections(rows);

    expect(grouped.get('team_channels')?.rows.map((row) => row.id)).toEqual([
      'channel:acme',
      'channel:zeta',
      'channel:deals',
      'status:team_channels',
    ]);
    expect(grouped.get('label:manual')?.rows.map((row) => row.id)).toEqual(
      open ? ['channel:acme:label:manual'] : []
    );
    expect(grouped.get('label:smart')?.rows.map((row) => row.id)).toEqual(
      open ? ['channel:zeta:label:smart'] : []
    );
    expect(new Set(rows.map((row) => row.id)).size).toBe(rows.length);
  }
);

it.each([true, false])(
  'keeps assigned public and private channels in All channels when custom sections are open=%s',
  (open) => {
    const publicChannel = channel('public', 'Public', 'public');
    const privateChannel = channel('private', 'Private', 'private');
    const channels = [publicChannel, privateChannel];
    const channelsById = new Map(channels.map((item) => [item.id, item]));
    const sections = buildSectionedChannelRows({
      labels: [
        { ...label('manual', 'Manual', ['public']), teamId: undefined },
        {
          ...label('smart', 'Smart', ['private']),
          teamId: undefined,
          rule: { attribute: 'name', contains: 'Private' },
        },
      ],
      channels,
      channelsById,
      isLabelOpen: () => open,
    });
    const rows = buildSectionedRailRows(
      'browse',
      {
        favorites: true,
        direct_messages: true,
        team_channels: true,
        channels: true,
      },
      {
        favorites: [],
        direct_messages: [],
        team_channels: [],
        channels,
        recents: [],
        threads: [],
      },
      sections
    );
    const grouped = groupChannelRailSections(rows);

    expect([...grouped.keys()]).toEqual([
      'favorites',
      'direct_messages',
      'team_channels',
      'label:manual',
      'label:smart',
      'channels',
    ]);
    expect(grouped.get('team_channels')?.rows.map((row) => row.id)).toEqual([
      'status:team_channels',
    ]);
    expect(grouped.get('channels')?.rows.map((row) => row.id)).toEqual([
      'channel:public',
      'channel:private',
      'status:channels',
    ]);
    expect(grouped.get('label:manual')?.rows.map((row) => row.id)).toEqual(
      open ? ['channel:public:label:manual'] : []
    );
    expect(grouped.get('label:smart')?.rows.map((row) => row.id)).toEqual(
      open ? ['channel:private:label:smart'] : []
    );
    expect(new Set(rows.map((row) => row.id)).size).toBe(rows.length);
  }
);

it('keeps section membership and navigation together after reordering with stale or duplicate keys', () => {
  const rows = buildSectionedRailRows(
    'browse',
    {
      favorites: true,
      direct_messages: true,
      team_channels: true,
      channels: true,
    },
    {
      favorites: [],
      direct_messages: [],
      team_channels: [deals],
      channels: [channel('private', 'Private', 'private')],
      recents: [],
      threads: [],
    },
    [
      { kind: 'label', label: label('first', 'First', ['acme']) },
      { kind: 'conversation', channel: acme, labelId: 'first' },
    ],
    {
      order: ['label:removed', 'label:first', 'team_channels', 'label:first'],
      preferences: {},
      channelById: (id) => byId.get(id),
      unreadChannelIds: new Set(),
      referenceStatuses: { 'label:first': 'loading' },
    }
  );
  const grouped = groupChannelRailSections(rows);

  expect([...grouped.keys()]).toEqual([
    'label:first',
    'team_channels',
    'favorites',
    'direct_messages',
    'channels',
  ]);
  expect(grouped.get('label:first')?.rows.map((row) => row.id)).toEqual([
    'channel:acme:label:first',
    'reference-status:label:first',
  ]);
  expect(grouped.get('channels')?.rows.map((row) => row.id)).toEqual([
    'channel:private',
    'status:channels',
  ]);
  expect(new Set(rows.map((row) => row.id)).size).toBe(rows.length);
  expect([
    ...groupChannelRailSections(
      orderChannelRailSections(rows, ['favorites', 'channels'])
    ).keys(),
  ]).toEqual([
    'favorites',
    'label:first',
    'team_channels',
    'direct_messages',
    'channels',
  ]);
});

describe('hiding inactive conversations', () => {
  const now = Date.parse('2026-12-02T12:00:00Z');
  const recentDm = {
    ...channel('recent-dm', 'Bob', 'direct_message'),
    updatedAt: '2026-12-01T12:00:00Z',
  };
  const staleDm = {
    ...channel('stale-dm', 'Eric', 'direct_message'),
    updatedAt: '2026-10-01T12:00:00Z',
  };
  const engineering = {
    ...channel('engineering', 'engineering'),
    updatedAt: '2026-12-02T10:00:00Z',
  };
  const alerts = {
    ...channel('alerts', 'Alerts'),
    updatedAt: '2026-12-02T11:00:00Z',
  };
  const expanded = {
    favorites: true,
    direct_messages: true,
    team_channels: true,
    channels: true,
  };
  const rows = (
    preferences: Parameters<typeof buildSectionedRailRows>[4] extends infer O
      ? O extends { preferences: infer P }
        ? P
        : never
      : never,
    directMessages = [recentDm, staleDm]
  ) =>
    groupChannelRailSections(
      buildSectionedRailRows(
        'browse',
        expanded,
        {
          favorites: [],
          direct_messages: directMessages,
          team_channels: [alerts, engineering],
          channels: [],
          recents: [],
          threads: [],
        },
        [],
        {
          preferences,
          channelById: () => undefined,
          unreadChannelIds: new Set(),
          activity: {
            now,
            unreadChannelIds: new Set(),
            isMentioned: () => false,
            isMuted: (id) => id === 'alerts',
          },
          sourceTails: {
            direct_messages: directMessages.at(-1),
            team_channels: engineering,
          },
        }
      )
    );

  it('drops stale and muted conversations and stops paging past them', () => {
    const grouped = rows({});

    expect(grouped.get('direct_messages')?.rows).toEqual([
      expect.objectContaining({ id: 'channel:recent-dm' }),
      expect.objectContaining({
        id: 'status:direct_messages',
        inactive: { hidden: 1, more: 'none' },
      }),
    ]);
    expect(grouped.get('team_channels')?.rows).toEqual([
      expect.objectContaining({ id: 'channel:engineering' }),
      expect.objectContaining({
        id: 'status:team_channels',
        inactive: { hidden: 1, more: 'auto' },
      }),
    ]);
  });

  it('keeps reading pages while the loaded ones are all recent', () => {
    const status = rows({}, [recentDm])
      .get('direct_messages')
      ?.rows.find((row) => row.kind === 'status');

    expect(status).toMatchObject({ inactive: { hidden: 0, more: 'auto' } });
  });

  it('keeps a section muted as a whole, channel by channel', () => {
    const grouped = groupChannelRailSections(
      buildSectionedRailRows(
        'browse',
        expanded,
        {
          favorites: [],
          direct_messages: [],
          team_channels: [alerts, engineering],
          channels: [],
          recents: [],
          threads: [],
        },
        [],
        {
          preferences: {},
          channelById: () => undefined,
          unreadChannelIds: new Set(),
          activity: {
            now,
            unreadChannelIds: new Set(),
            isMentioned: () => false,
            isMuted: () => true,
          },
        }
      )
    );

    expect(
      grouped
        .get('team_channels')
        ?.rows.filter((row) => row.kind === 'conversation')
        .map((row) => row.id)
    ).toEqual(['channel:alerts', 'channel:engineering']);
  });

  it('judges whole-section muting by every member, not the Unread only rows', () => {
    const quiet = { ...channel('quiet', 'quiet'), updatedAt: alerts.updatedAt };
    const ids = (unreadOnly: boolean) =>
      groupChannelRailSections(
        buildSectionedRailRows(
          'browse',
          expanded,
          {
            favorites: [],
            direct_messages: [],
            team_channels: [alerts, quiet, engineering],
            channels: [],
            recents: [],
            threads: [],
          },
          [],
          {
            preferences: { team_channels: { unreadOnly } },
            channelById: () => undefined,
            unreadChannelIds: new Set(['alerts', 'quiet']),
            activity: {
              now,
              unreadChannelIds: new Set(['alerts', 'quiet']),
              isMentioned: () => false,
              isMuted: (id) => id !== 'engineering',
            },
          }
        )
      )
        .get('team_channels')
        ?.rows.filter((row) => row.kind === 'conversation')
        .map((row) => row.id);

    expect(ids(true)).toEqual([]);
    expect(ids(false)).toEqual(['channel:engineering']);
  });

  it('stops keyboard paging where the section stopped at inactive conversations', () => {
    const built = buildSectionedRailRows(
      'browse',
      expanded,
      {
        favorites: [],
        direct_messages: [recentDm, staleDm],
        team_channels: [],
        channels: [],
        recents: [],
        threads: [],
      },
      [],
      {
        preferences: {},
        channelById: () => undefined,
        unreadChannelIds: new Set(),
        activity: {
          now,
          unreadChannelIds: new Set(),
          isMentioned: () => false,
          isMuted: () => false,
        },
        sourceTails: { direct_messages: staleDm },
      }
    );
    const last = built.find((row) => row.id === 'channel:recent-dm');

    expect(last && getChannelRailPaginationScope(last, built, expanded)).toBe(
      undefined
    );
  });

  it('shows every conversation in a section that turned it off', () => {
    const grouped = rows({ direct_messages: { hideInactive: false } });

    expect(grouped.get('direct_messages')?.rows.map((row) => row.id)).toEqual([
      'channel:recent-dm',
      'channel:stale-dm',
      'status:direct_messages',
    ]);
    expect(
      grouped
        .get('direct_messages')
        ?.rows.some((row) => row.kind === 'status' && row.inactive)
    ).toBe(false);
  });
});

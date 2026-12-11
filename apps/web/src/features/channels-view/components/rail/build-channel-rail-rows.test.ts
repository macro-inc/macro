import type { ChannelEntity } from '@entity';
import type { ChannelLabel } from '@service-storage/generated/schemas/channelLabel';
import { describe, expect, it } from 'vitest';
import type { ChannelSectionKey, ChannelSectionPreferences } from '../../types';
import {
  buildChannelRailRows,
  buildChannelSectionRows,
} from './build-channel-rail-rows';
import {
  buildChannelSectionRows as buildSectionedChannelRows,
  buildChannelRailRows as buildSectionedRailRows,
  groupChannelRailSections,
  keepUnchangedRows,
  keepUnchangedSections,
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

it('keeps unchanged rows and sections across rebuilds, so only changed ones rerun', () => {
  const expanded = {
    favorites: true,
    direct_messages: true,
    team_channels: true,
    channels: true,
  };
  const build = (privateName: string) =>
    buildSectionedRailRows(
      'browse',
      expanded,
      {
        favorites: [],
        direct_messages: [],
        // Each rebuild reads new copies of the same records.
        team_channels: [{ ...deals }],
        channels: [channel('private', privateName, 'private')],
        recents: [],
        threads: [],
      },
      [],
      {
        order: [],
        preferences: {},
        channelById: (id) => byId.get(id),
        unreadChannelIds: new Set(),
        referenceStatuses: {},
      }
    );
  const rows = build('Private');
  const sections = groupChannelRailSections(rows);

  const same = keepUnchangedRows(rows, build('Private'));
  expect(same).toBe(rows);
  expect(keepUnchangedSections(sections, groupChannelRailSections(same))).toBe(
    sections
  );

  const renamed = keepUnchangedRows(rows, build('Renamed'));
  expect(renamed).not.toBe(rows);
  const changed = renamed.filter((row, index) => row !== rows[index]);
  expect(changed.map((row) => row.id)).toEqual(['channel:private']);
  const regrouped = keepUnchangedSections(
    sections,
    groupChannelRailSections(renamed)
  );
  expect(regrouped).not.toBe(sections);
  expect(regrouped.get('team_channels')).toBe(sections.get('team_channels'));
  expect(regrouped.get('channels')).not.toBe(sections.get('channels'));
});

describe('Direct messages groups', () => {
  const teammate = channel('teammate', 'Ada', 'direct_message');
  const quiet = channel('quiet', 'Bea', 'direct_message');
  const client = channel('client', 'Cy', 'direct_message');
  const vendor = channel('vendor', 'Dee', 'direct_message');
  const dms = [teammate, quiet, client, vendor];
  const dmById = new Map(dms.map((item) => [item.id, item]));
  const groupOf: Record<string, 'team' | 'external' | undefined> = {
    teammate: 'team',
    quiet: 'team',
    client: 'external',
    vendor: 'external',
  };
  const expanded = {
    favorites: false,
    team_channels: false,
    channels: false,
    direct_messages: true,
  };
  const rows = (
    options: {
      direct_messages?: ChannelEntity[];
      open?: boolean;
      collapsed?: readonly ('team' | 'external')[];
      unread?: readonly string[];
      preferences?: Partial<
        Record<ChannelSectionKey, ChannelSectionPreferences>
      >;
      grouped?: boolean;
    } = {}
  ) =>
    groupChannelRailSections(
      buildSectionedRailRows(
        'browse',
        { ...expanded, direct_messages: options.open ?? true },
        {
          favorites: [],
          team_channels: [],
          channels: [],
          direct_messages: options.direct_messages ?? dms,
          recents: [],
          threads: [],
        },
        [],
        {
          preferences: options.preferences ?? {},
          channelById: (id) => dmById.get(id),
          unreadChannelIds: new Set(options.unread ?? []),
          directMessageGroupOf:
            options.grouped === false ? undefined : (dm) => groupOf[dm.id],
          isDirectMessageGroupOpen: (group) =>
            !(options.collapsed ?? []).includes(group),
        }
      )
    )
      .get('direct_messages')
      ?.rows.map((row) => row.id);

  it('lists Team, then External, under Direct messages', () => {
    expect(rows()).toEqual([
      'direct-message-group:team',
      'channel:teammate',
      'channel:quiet',
      'direct-message-group:external',
      'channel:client',
      'channel:vendor',
      'status:direct_messages',
    ]);
  });

  it('lists one flat Direct messages list when not grouped', () => {
    expect(rows({ grouped: false })).toEqual([
      'channel:teammate',
      'channel:quiet',
      'channel:client',
      'channel:vendor',
      'status:direct_messages',
    ]);
  });

  it('leaves a DM in neither group out of the list', () => {
    groupOf.vendor = undefined;
    try {
      expect(rows()).not.toContain('channel:vendor');
    } finally {
      groupOf.vendor = 'external';
    }
  });

  it('keeps an empty Team heading and leaves out an empty External one', () => {
    const team = rows({ direct_messages: [client] });
    expect(team).toEqual([
      'direct-message-group:team',
      'direct-message-group:external',
      'channel:client',
      'status:direct_messages',
    ]);
    expect(rows({ direct_messages: [teammate] })).toEqual([
      'direct-message-group:team',
      'channel:teammate',
      'status:direct_messages',
    ]);
  });

  it('shows only unread conversations of a collapsed group', () => {
    expect(rows({ collapsed: ['team'], unread: ['quiet', 'client'] })).toEqual([
      'direct-message-group:team',
      'channel:quiet',
      'direct-message-group:external',
      'channel:client',
      'channel:vendor',
      'status:direct_messages',
    ]);
  });

  it('hides group headings while Direct messages is collapsed', () => {
    expect(rows({ open: false, unread: ['client'] })).toEqual([
      'channel:client',
    ]);
  });

  it('drops an open group’s heading when Unread only leaves it nothing', () => {
    const unreadOnly = { direct_messages: { unreadOnly: true } };
    expect(rows({ preferences: unreadOnly })).toEqual([
      'status:direct_messages',
    ]);
    expect(
      rows({ preferences: unreadOnly, unread: ['client'], collapsed: ['team'] })
    ).toEqual([
      'direct-message-group:team',
      'direct-message-group:external',
      'channel:client',
      'status:direct_messages',
    ]);
  });

  it('sorts and filters each group by its own choices, else the section’s', () => {
    expect(
      rows({
        unread: ['quiet', 'client'],
        preferences: {
          direct_messages: { unreadOnly: true },
          'direct_messages:external': { unreadOnly: false },
        },
      })
    ).toEqual([
      'direct-message-group:team',
      'channel:quiet',
      'direct-message-group:external',
      'channel:client',
      'channel:vendor',
      'status:direct_messages',
    ]);
  });
});

import { plainMessageLine } from '@core/util/plain-message-line';
import type { TeamAgent } from '@service-auth/team-agents';
import { describe, expect, it } from 'vitest';
import {
  foldTeammates,
  matchTeammates,
  ownedTeammates,
  type TeammateDm,
  type TeammatePresence,
  teammateFaceDimmed,
  teammateListState,
  teammateRows,
  teammateSectionState,
} from './teammate-agents';

const label = (presence: TeammatePresence) => `<${presence}>`;

describe('plainMessageLine', () => {
  it('flattens nested quote prefixes while preserving comparison text', () => {
    expect(
      plainMessageLine('> > **Nested** [comment](https://example.com)')
    ).toBe('Nested comment');
    expect(plainMessageLine('> > ## Compare value > limit')).toBe(
      'Compare value > limit'
    );
  });
});

describe('teammateRows', () => {
  it('reads badge and line from the agent and its DM, newest first', () => {
    const agents: TeamAgent[] = [
      {
        userId: 'macro|ada@example.com',
        name: 'Ada',
        teamId: 'team-1',
        status: 'running',
        computerId: 'computer-1',
        createdAt: '2026-11-01T00:00:00Z',
        jobDescription: 'Keeps the books',
        personality: '',
        activity: {
          kind: 'working',
          line: 'Reconciling November invoices',
          at: '2026-12-01T10:00:00Z',
        },
      },
      {
        userId: 'macro|bo@example.com',
        name: 'Bo',
        teamId: 'team-1',
        status: 'running',
        computerId: 'computer-2',
        createdAt: '2026-11-02T00:00:00Z',
        jobDescription: 'Answers support',
        personality: '',
      },
      {
        userId: 'macro|cy@example.com',
        name: 'Cy',
        teamId: 'team-1',
        status: 'unhealthy',
        computerId: 'computer-3',
        createdAt: '2026-11-03T00:00:00Z',
        jobDescription: 'Writes release notes',
        personality: '',
      },
      {
        userId: 'macro|di@example.com',
        name: 'Di',
        teamId: 'team-1',
        status: 'released',
        createdAt: '2026-11-04T00:00:00Z',
        jobDescription: 'Gone',
        personality: '',
      },
    ];
    const dms: Record<string, TeammateDm> = {
      'macro|bo@example.com': {
        channelId: 'dm-bo',
        typing: false,
        viewedAt: Date.parse('2026-12-01T11:00:00Z'),
        latest: {
          text: 'Done: **three** tickets [closed](https://example.com)',
          at: Date.parse('2026-12-01T12:00:00Z'),
          fromAgent: true,
        },
      },
    };

    const rows = teammateRows(agents, (agent) => dms[agent.userId], label);

    expect(
      rows.map((row) => ({
        name: row.agent.name,
        presence: row.presence,
        line: row.line,
        channelId: row.dm?.channelId,
      }))
    ).toEqual([
      {
        name: 'Bo',
        presence: 'waiting',
        line: 'Done: three tickets closed',
        channelId: 'dm-bo',
      },
      {
        name: 'Ada',
        presence: 'working',
        line: 'Reconciling November invoices',
        channelId: undefined,
      },
      {
        name: 'Cy',
        presence: 'offline',
        line: '<offline>',
        channelId: undefined,
      },
    ]);
  });

  it('reads a typing teammate as working and a seen reply as online', () => {
    const agent: TeamAgent = {
      userId: 'macro|bo@example.com',
      name: 'Bo',
      teamId: 'team-1',
      status: 'running',
      computerId: 'computer-2',
      createdAt: '2026-11-02T00:00:00Z',
      jobDescription: 'Answers support',
      personality: '',
    };
    const seen: TeammateDm = {
      channelId: 'dm-bo',
      typing: false,
      viewedAt: Date.parse('2026-12-01T13:00:00Z'),
      latest: {
        text: 'All set',
        at: Date.parse('2026-12-01T12:00:00Z'),
        fromAgent: true,
      },
    };

    expect(teammateRows([agent], () => seen, label)[0]?.presence).toBe(
      'online'
    );
    expect(
      teammateRows([agent], () => ({ ...seen, typing: true }), label)[0]
    ).toMatchObject({ presence: 'working', line: '<working>' });
    expect(
      teammateRows(
        [{ ...agent, status: 'paused', computerId: undefined }],
        () => undefined,
        label
      )[0]?.presence
    ).toBe('noComputer');
  });
});

describe('matchTeammates and foldTeammates', () => {
  it('matches by name and folds after five', () => {
    const names = ['Ada', 'Bo', 'Cy', 'Di', 'Ed', 'Flo', 'Gus'];
    const rows = teammateRows(
      names.map((name) => ({
        userId: `macro|${name}@example.com`,
        name,
        teamId: 'team-1',
        status: 'running',
        computerId: `computer-${name}`,
        createdAt: '2026-11-01T00:00:00Z',
        jobDescription: '',
        personality: '',
      })),
      () => undefined,
      label
    );

    expect(matchTeammates(rows, ' fl ').map((row) => row.agent.name)).toEqual([
      'Flo',
    ]);
    const folded = foldTeammates(rows, false);
    expect(folded.shown.map((row) => row.agent.name)).toEqual([
      'Ada',
      'Bo',
      'Cy',
      'Di',
      'Ed',
    ]);
    expect(folded.hidden).toBe(2);
    expect(foldTeammates(rows, true).hidden).toBe(0);
  });
});

describe('teammateListState', () => {
  // Without a team id the agents read is disabled, and a disabled read with
  // no data reports 'pending' forever.
  it('settles when the viewer has no team', () => {
    expect(
      teammateListState({ status: 'success', hasTeam: false }, 'pending')
    ).toBe('noTeam');
  });

  it('fails when the team read fails', () => {
    expect(
      teammateListState({ status: 'error', hasTeam: false }, 'pending')
    ).toBe('failed');
  });

  it('loads while the team is read', () => {
    expect(
      teammateListState({ status: 'pending', hasTeam: false }, 'pending')
    ).toBe('loading');
  });

  it('follows the agents read once the team is known', () => {
    const team = { status: 'success', hasTeam: true } as const;
    expect(teammateListState(team, 'pending')).toBe('loading');
    expect(teammateListState(team, 'error')).toBe('failed');
    expect(teammateListState(team, 'success')).toBe('ready');
  });

  it('keeps a team read before a failed refresh', () => {
    expect(
      teammateListState({ status: 'error', hasTeam: true }, 'success')
    ).toBe('ready');
  });
});

describe('teammateFaceDimmed', () => {
  it('dims the face only while the teammate is away, not while it sets up', () => {
    expect(teammateFaceDimmed('settingUp')).toBe(false);
    expect(teammateFaceDimmed('setupFailed')).toBe(false);
    expect(teammateFaceDimmed('online')).toBe(false);
    expect(teammateFaceDimmed('offline')).toBe(true);
    expect(teammateFaceDimmed('noComputer')).toBe(true);
  });
});

describe('ownedTeammates', () => {
  const viewer = 'macro|viewer@example.com';
  const teammateOwner = 'macro|other@example.com';
  const agents: TeamAgent[] = [
    {
      userId: 'macro|ada@example.com',
      name: 'Ada',
      teamId: 'team-1',
      status: 'running',
      computerId: 'computer-1',
      createdAt: '2026-11-01T00:00:00Z',
      createdBy: viewer,
      jobDescription: 'Owned by viewer',
      personality: '',
    },
    {
      userId: 'macro|bo@example.com',
      name: 'Bo',
      teamId: 'team-1',
      status: 'running',
      computerId: 'computer-2',
      createdAt: '2026-11-02T00:00:00Z',
      createdBy: teammateOwner,
      jobDescription: 'Owned by another team member',
      personality: '',
    },
    {
      userId: 'macro|cy@example.com',
      name: 'Cy',
      teamId: 'team-1',
      status: 'running',
      computerId: 'computer-3',
      createdAt: '2026-11-03T00:00:00Z',
      createdBy: null,
      jobDescription: 'Orphaned agent',
      personality: '',
    },
  ];

  it('keeps only agents owned by the current user and hides others', () => {
    const owned = ownedTeammates(
      agents,
      viewer,
      (agent) => agent.createdBy ?? teammateOwner
    );

    expect(owned.map((agent) => agent.name)).toEqual(['Ada']);
  });

  it('returns empty when the current user owns no agents even if teammates have agents', () => {
    const owned = ownedTeammates(
      agents,
      'macro|nobody@example.com',
      (agent) => agent.createdBy ?? teammateOwner
    );

    expect(owned).toEqual([]);
  });

  it('returns empty when the viewer id is unavailable', () => {
    expect(
      ownedTeammates(agents, undefined, (agent) => agent.createdBy ?? undefined)
    ).toEqual([]);
  });
});

describe('teammateSectionState', () => {
  it('shows the empty state when the user owns zero agents and can invite', () => {
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'ready',
        searching: false,
        rowCount: 0,
        matchingCount: 0,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('empty');
  });

  it('hides the section when the user owns zero agents and cannot invite', () => {
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'ready',
        searching: false,
        rowCount: 0,
        matchingCount: 0,
        draftCount: 0,
        canInvite: false,
      })
    ).toBe('hidden');
  });

  it('shows the list when the user owns agents or has an active draft', () => {
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'ready',
        searching: false,
        rowCount: 2,
        matchingCount: 2,
        draftCount: 0,
        canInvite: false,
      })
    ).toBe('list');
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'ready',
        searching: false,
        rowCount: 0,
        matchingCount: 0,
        draftCount: 1,
        canInvite: true,
      })
    ).toBe('list');
  });

  it('hides while searching with no matching owned agents and while disabled', () => {
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'ready',
        searching: true,
        rowCount: 2,
        matchingCount: 0,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('hidden');
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'ready',
        searching: true,
        rowCount: 2,
        matchingCount: 1,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('list');
    expect(
      teammateSectionState({
        enabled: false,
        listState: 'ready',
        searching: false,
        rowCount: 2,
        matchingCount: 2,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('hidden');
  });

  it('surfaces loading and failure states unless searching', () => {
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'loading',
        searching: false,
        rowCount: 0,
        matchingCount: 0,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('loading');
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'loading',
        searching: true,
        rowCount: 0,
        matchingCount: 0,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('hidden');
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'failed',
        searching: false,
        rowCount: 0,
        matchingCount: 0,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('failed');
    expect(
      teammateSectionState({
        enabled: true,
        listState: 'failed',
        searching: false,
        rowCount: 1,
        matchingCount: 1,
        draftCount: 0,
        canInvite: true,
      })
    ).toBe('list');
  });
});

import { describe, expect, it } from 'vitest';
import {
  buildLinkSharePayload,
  buildLinkShareScopePayload,
  buildTeamSharePayload,
  capPublicLinkLevel,
  getLinkShareScope,
  getLinkShareScopeCopy,
  getShareItemNoun,
  getShareStatus,
  getTeamShareScope,
  isTeamShareSupportedForItem,
  LINK_SHARE_SCOPE_OPTIONS,
  linkShareLevelsForScope,
  TEAM_SHARE_SCOPE_OPTIONS,
  teamShareScopeOptionsForItem,
} from './linkShare';

describe('isTeamShareSupportedForItem', () => {
  it.each([
    'document',
    'chat',
    'call',
    'project',
    'agent_session',
    'initiative',
  ] as const)('supports %s', (itemType) => {
    expect(isTeamShareSupportedForItem(itemType)).toBe(true);
  });

  it.each(['email'] as const)(
    'does not offer team access for %s',
    (itemType) => {
      expect(isTeamShareSupportedForItem(itemType)).toBe(false);
    }
  );
});

describe('getShareItemNoun', () => {
  it.each([
    ['document', 'document'],
    ['chat', 'chat'],
    ['call', 'call'],
    ['email', 'email thread'],
    ['agent_session', 'agent session'],
    ['project', 'folder'],
    ['initiative', 'project'],
  ] as const)('names %s as "%s"', (itemType, noun) => {
    expect(getShareItemNoun(itemType)).toBe(noun);
  });
});

describe('getLinkShareScope', () => {
  it.each([null, undefined])('maps %s to NONE', (linkShare) => {
    expect(getLinkShareScope(linkShare)).toBe('NONE');
  });

  it.each(['PUBLIC', 'TEAM'] as const)('preserves %s', (linkShare) => {
    expect(getLinkShareScope(linkShare)).toBe(linkShare);
  });
});

describe('buildLinkSharePayload', () => {
  it('clears the scope and access level when link sharing is disabled', () => {
    expect(buildLinkSharePayload('NONE', 'edit')).toEqual({
      linkShare: null,
      linkShareAccessLevel: null,
    });
  });

  it.each(['PUBLIC', 'TEAM'] as const)(
    'defaults a newly enabled %s link to view access',
    (scope) => {
      expect(buildLinkSharePayload(scope, null)).toEqual({
        linkShare: scope,
        linkShareAccessLevel: 'view',
      });
    }
  );

  it('keeps the selected access level independent from the link scope', () => {
    expect(buildLinkSharePayload('TEAM', 'edit')).toEqual({
      linkShare: 'TEAM',
      linkShareAccessLevel: 'edit',
    });
  });
});

describe('buildLinkShareScopePayload', () => {
  it('uses view when enabling a new link even if a stale access level exists', () => {
    expect(buildLinkShareScopePayload('NONE', 'PUBLIC', 'edit')).toEqual({
      linkShare: 'PUBLIC',
      linkShareAccessLevel: 'view',
    });
  });

  it('preserves the access level when switching an enabled link scope', () => {
    expect(buildLinkShareScopePayload('PUBLIC', 'TEAM', 'edit')).toEqual({
      linkShare: 'TEAM',
      linkShareAccessLevel: 'edit',
    });
  });
});

describe('link share copy', () => {
  it('provides None, Public, and Team selector options', () => {
    expect(LINK_SHARE_SCOPE_OPTIONS).toEqual([
      { value: 'NONE', label: 'Only people with access' },
      { value: 'PUBLIC', label: 'Anyone with the link' },
      { value: 'TEAM', label: 'Team members with the link' },
    ]);
  });

  it('explains public links', () => {
    expect(getLinkShareScopeCopy('PUBLIC')).toEqual({
      label: 'Anyone with the link',
      title: 'Anyone with the link',
      description: 'Anyone with the link can access this item.',
    });
  });

  it('distinguishes team links from explicit team or channel sharing', () => {
    const copy = getLinkShareScopeCopy('TEAM');

    expect(copy.title).toBe('Team members with the link');
    expect(copy.description).toContain("Members of the owner's team");
    expect(copy.description).toContain('Others need to be added separately');
  });
});

describe('team share payload', () => {
  it('lists None plus the allowed team levels', () => {
    expect(TEAM_SHARE_SCOPE_OPTIONS).toEqual([
      { value: 'NONE', label: 'No team access' },
      { value: 'view', label: 'Can view' },
      { value: 'comment', label: 'Can comment' },
      { value: 'edit', label: 'Can edit' },
    ]);
  });

  it('limits calls to None and View', () => {
    expect(teamShareScopeOptionsForItem('call')).toEqual([
      { value: 'NONE', label: 'No team access' },
      { value: 'view', label: 'Can view' },
    ]);
    expect(teamShareScopeOptionsForItem('document')).toEqual([
      { value: 'NONE', label: 'No team access' },
      { value: 'view', label: 'Can view' },
      { value: 'comment', label: 'Can comment' },
      { value: 'edit', label: 'Can edit' },
    ]);
    expect(teamShareScopeOptionsForItem('project')).toEqual([
      { value: 'NONE', label: 'No team access' },
      { value: 'view', label: 'Can view' },
      { value: 'comment', label: 'Can comment' },
      { value: 'edit', label: 'Can edit' },
    ]);
  });

  it.each([undefined, null, 'owner'] as const)(
    'treats %s as no explicit team share',
    (level) => {
      expect(getTeamShareScope(level)).toBe('NONE');
    }
  );

  it.each(['view', 'comment', 'edit'] as const)(
    'preserves explicit %s team access',
    (level) => {
      expect(getTeamShareScope(level)).toBe(level);
      expect(buildTeamSharePayload(level)).toEqual({
        teamShareAccessLevel: level,
      });
    }
  );

  it('clears team sharing with an explicit null', () => {
    expect(buildTeamSharePayload('NONE')).toEqual({
      teamShareAccessLevel: null,
    });
  });
});

describe('getShareStatus', () => {
  it.each([
    ['PUBLIC', true, 'Public'],
    ['TEAM', true, 'Team'],
    [null, true, 'Shared'],
    [null, false, 'Just me'],
  ] as const)(
    'uses %s with explicit shares %s for the %s status',
    (linkShare, hasExplicitShares, expectedLabel) => {
      expect(getShareStatus(linkShare, hasExplicitShares).label).toBe(
        expectedLabel
      );
    }
  );

  it('uses link-specific tooltip copy for team links', () => {
    expect(getShareStatus('TEAM', false).tooltip).toBe(
      getLinkShareScopeCopy('TEAM').description
    );
  });
});

it('reports default team sharing instead of claiming the project is private', () => {
  expect(getShareStatus(null, false, 'view')).toEqual({
    label: 'Team',
    tooltip: "Shared directly with the owner's team.",
  });
  expect(getShareStatus('PUBLIC', false, 'view').label).toBe('Public');
});

describe('linkShareLevelsForScope', () => {
  const allowed = ['view', 'comment', 'edit'] as const;

  it('offers only view on a public link that must stay view-only', () => {
    expect(linkShareLevelsForScope('PUBLIC', allowed, true)).toEqual(['view']);
  });

  it.each(['TEAM', 'NONE'] as const)(
    'keeps every level on a %s link',
    (scope) => {
      expect(linkShareLevelsForScope(scope, allowed, true)).toBe(allowed);
    }
  );

  it('keeps every level on a public link otherwise', () => {
    expect(linkShareLevelsForScope('PUBLIC', allowed, false)).toBe(allowed);
  });
});

describe('capPublicLinkLevel', () => {
  it('holds a public link to view when it must stay view-only', () => {
    expect(
      capPublicLinkLevel(
        { linkShare: 'PUBLIC', linkShareAccessLevel: 'edit' },
        true
      )
    ).toEqual({ linkShare: 'PUBLIC', linkShareAccessLevel: 'view' });
  });

  it('leaves team links and other items alone', () => {
    const team = { linkShare: 'TEAM', linkShareAccessLevel: 'edit' } as const;
    const open = { linkShare: 'PUBLIC', linkShareAccessLevel: 'edit' } as const;
    expect(capPublicLinkLevel(team, true)).toBe(team);
    expect(capPublicLinkLevel(open, false)).toBe(open);
  });
});

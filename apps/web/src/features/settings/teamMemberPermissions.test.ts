import { SeatPlan } from '@service-auth/generated/schemas/seatPlan';
import type { TeamMember } from '@service-auth/generated/schemas/teamMember';
import { TeamRole } from '@service-auth/generated/schemas/teamRole';
import { describe, expect, it } from 'vitest';
import { canResendInvite, inviteResendAvailableAt } from './teamInviteResend';
import {
  canInviteToTeam,
  canRemoveTeamMember,
  isTeamAdminOrOwner,
} from './teamMemberPermissions.ts';

const TEAM_ID = 'team-id';
const ACTING_USER_ID = 'acting-user-id';

function teamMember(userId: string, role: TeamRole): TeamMember {
  return {
    plan: SeatPlan.premium,
    role,
    team_id: TEAM_ID,
    user_id: userId,
  };
}

describe('canInviteToTeam', function () {
  it.each([
    [TeamRole.owner, false, true],
    [TeamRole.admin, false, true],
    [TeamRole.member, true, true],
    [TeamRole.member, false, false],
    [undefined, false, false],
  ])(
    'lets the %s role invite when member invites are %s: %s',
    function (role, allowNonAdminInvites, expected) {
      expect(canInviteToTeam(role, allowNonAdminInvites)).toBe(expected);
    }
  );
});

describe('isTeamAdminOrOwner', function () {
  it.each([
    [TeamRole.owner, true],
    [TeamRole.admin, true],
    [TeamRole.member, false],
    [undefined, false],
  ])('identifies the %s role as authorized: %s', function (role, expected) {
    expect(isTeamAdminOrOwner(role)).toBe(expected);
  });
});

describe('canRemoveTeamMember', function () {
  const ordinaryMember = teamMember('member-id', TeamRole.member);
  const peerAdmin = teamMember('peer-admin-id', TeamRole.admin);
  const owner = teamMember('owner-id', TeamRole.owner);

  it.each([
    [TeamRole.owner, true],
    [TeamRole.admin, true],
    [TeamRole.member, false],
    [undefined, false],
  ])(
    'allows the %s role to remove an ordinary member: %s',
    function (role, expected) {
      expect(canRemoveTeamMember(ACTING_USER_ID, role, ordinaryMember)).toBe(
        expected
      );
    }
  );

  it.each([TeamRole.owner, TeamRole.admin])(
    'allows the %s role to remove a peer admin',
    function (role) {
      expect(canRemoveTeamMember(ACTING_USER_ID, role, peerAdmin)).toBe(true);
    }
  );

  it.each([TeamRole.owner, TeamRole.admin])(
    'prevents the %s role from removing themselves',
    function (role) {
      const actingMember = teamMember(ACTING_USER_ID, role);

      expect(canRemoveTeamMember(ACTING_USER_ID, role, actingMember)).toBe(
        false
      );
    }
  );

  it.each([TeamRole.owner, TeamRole.admin])(
    'prevents the %s role from removing the owner',
    function (role) {
      expect(canRemoveTeamMember(ACTING_USER_ID, role, owner)).toBe(false);
    }
  );

  it('prevents removal when the acting user ID is unavailable', function () {
    expect(canRemoveTeamMember(undefined, TeamRole.admin, ordinaryMember)).toBe(
      false
    );
  });
});

const lastSentAt = '2026-10-20T12:00:00.000Z';

describe('canResendInvite', () => {
  it('waits out the invite email rate limit', () => {
    expect(canResendInvite(lastSentAt, new Date('2026-10-20T12:30:00Z'))).toBe(
      false
    );
    expect(canResendInvite(lastSentAt, new Date('2026-10-20T12:59:59Z'))).toBe(
      false
    );
  });

  it('allows a resend an hour after the last email', () => {
    expect(canResendInvite(lastSentAt, new Date('2026-10-20T13:00:00Z'))).toBe(
      true
    );
  });
});

describe('inviteResendAvailableAt', () => {
  it('is an hour after the last email', () => {
    expect(inviteResendAvailableAt(lastSentAt).toISOString()).toBe(
      '2026-10-20T13:00:00.000Z'
    );
  });
});

import type { TeamMember } from '@service-auth/generated/schemas/teamMember';
import { TeamRole } from '@service-auth/generated/schemas/teamRole';
import { match } from 'ts-pattern';
import type { PaidPlanTier } from '../../paywall/plans';
import type {
  BillingSimulation,
  LabTeamRole,
} from '../core/billing-simulation';

const LAB_TEAM_ID = 'billing-lab-team';

const TEAM_ROLES: Record<LabTeamRole, TeamRole> = {
  owner: TeamRole.owner,
  admin: TeamRole.admin,
  member: TeamRole.member,
};

/** The roster as the team API returns it, for the real Members rows. */
export function fixtureTeamMembers(state: BillingSimulation): TeamMember[] {
  return (state.team ?? []).map((member) => ({
    user_id: member.userId,
    team_id: LAB_TEAM_ID,
    role: TEAM_ROLES[member.role],
    plan: member.plan,
  }));
}

/** Pending seat changes, keyed by member, as the team API returns them. */
export function fixtureScheduledSeatPlans(
  state: BillingSimulation
): Record<string, { plan: PaidPlanTier }> {
  return Object.fromEntries(
    (state.team ?? []).flatMap((member) =>
      member.scheduledPlan
        ? [[member.userId, { plan: member.scheduledPlan }]]
        : []
    )
  );
}

export function labTeamRole(role: TeamRole): LabTeamRole | undefined {
  return match(role)
    .with(TeamRole.owner, () => 'owner' as const)
    .with(TeamRole.admin, () => 'admin' as const)
    .with(TeamRole.member, () => 'member' as const)
    .exhaustive(() => undefined);
}

import { useIsAuthenticated } from '@core/context/user';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAuthority } from '@service-storage/crm-access-authority';
import type { Accessor } from 'solid-js';

/**
 * Whether the viewer can use CRM: signed in, a member of a team with CRM, and
 * with access the server has confirmed. A first read that is pending or failed
 * is not access, so fields that link CRM records (the task composer's Customer /
 * Contact pill, a task's Companies and Contacts rows) appear once it answers; a
 * later read keeps them until it answers with a denial. Navigation and create
 * entry points keep `crmAccessAllowed`, which stays open until the server
 * denies access.
 */
export function useCanUseCrm(): Accessor<boolean> {
  const authenticated = useIsAuthenticated();
  const team = useCurrentTeamQuery();
  return () =>
    authenticated() === true &&
    crmAccessAuthority.provenAllowed() &&
    queryReadyGate(team) &&
    team.data?.team.crm_enabled === true;
}

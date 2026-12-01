import { useIsAuthenticated } from '@core/context/user';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAuthority } from '@service-storage/crm-access-authority';
import type { Accessor } from 'solid-js';

/**
 * Whether the viewer can use CRM: signed in, a member of a team with CRM, and
 * with access the server has proven. A first proof that is pending or failed is
 * not access, so fields that link CRM records (the task composer's Customer /
 * Contact pill, a task's Companies and Contacts rows) appear once the proof
 * arrives; a later re-check keeps them until it proves a denial. Navigation
 * and create entry points keep `crmAccessAllowed`, which stays open until
 * access is proven denied.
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

import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import type { Accessor } from 'solid-js';
import { createCustomersEntry } from './primitives/customers-entry';
import { useHasPipelines } from './queries/pipelines';

/** Whether navigation offers Customers to the signed-in person. */
export function useCustomersEntry(): Accessor<boolean> {
  const team = useCurrentTeamQuery(() => !crmAccessAllowed());
  return createCustomersEntry({
    allowed: crmAccessAllowed,
    teamId: () => (queryReadyGate(team) ? team.data?.team.id : undefined),
    hasPipelines: useHasPipelines,
  });
}

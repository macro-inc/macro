import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import type { Accessor } from 'solid-js';
import { useHasPipelines } from './queries/pipelines';

/**
 * Whether navigation offers Customers. Entry points keep it until CRM access
 * is proven denied; after that a member keeps it while a pipeline is shared
 * with them, the one part of Customers they can still open.
 */
export function useCustomersEntry(): Accessor<boolean> {
  const denied = () => !crmAccessAllowed();
  const team = useCurrentTeamQuery(denied);
  const hasPipelines = useHasPipelines(() =>
    denied() && queryReadyGate(team) ? team.data?.team.id : undefined
  );
  return () => crmAccessAllowed() || hasPipelines();
}

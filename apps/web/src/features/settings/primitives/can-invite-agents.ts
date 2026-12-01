import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { useMacroComputersRollout } from '@queries/computers/computers';

/**
 * Whether the viewer may invite an agent teammate: team admins and owners,
 * with agent teammates on and, because adding one buys its computer, Macro
 * computers too. A flag still loading counts as off.
 */
export function useCanInviteAgents(isAdminOrOwner: () => boolean) {
  const agentFlag = useFeatureFlag(enableAgentTeammates);
  const computersFlag = useMacroComputersRollout();
  return () =>
    isAdminOrOwner() &&
    !agentFlag().loading &&
    agentFlag().enabled &&
    !computersFlag().loading &&
    computersFlag().enabled;
}

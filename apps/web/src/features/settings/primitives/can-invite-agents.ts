import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { useMacroComputersRollout } from '@queries/computers/computers';

/**
 * Whether the viewer may invite an agent teammate: `allowed` for team admins
 * and owners with agent teammates on and, because adding one buys its
 * computer, Macro computers too; `loading` while a flag is still loading.
 */
export type InviteAgentsAccess =
  | 'loading'
  | 'allowed'
  | 'not_admin'
  | 'not_enabled';

export function useInviteAgentsAccess(isAdminOrOwner: () => boolean) {
  const agentFlag = useFeatureFlag(enableAgentTeammates);
  const computersFlag = useMacroComputersRollout();
  return (): InviteAgentsAccess => {
    if (!isAdminOrOwner()) return 'not_admin';
    if (agentFlag().loading || computersFlag().loading) return 'loading';
    return agentFlag().enabled && computersFlag().enabled
      ? 'allowed'
      : 'not_enabled';
  };
}

/** Whether to offer Invite Agent; a flag still loading counts as off. */
export function useCanInviteAgents(isAdminOrOwner: () => boolean) {
  const access = useInviteAgentsAccess(isAdminOrOwner);
  return () => access() === 'allowed';
}

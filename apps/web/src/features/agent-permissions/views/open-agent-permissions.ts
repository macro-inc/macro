import { useSettingsState } from '@core/constant/SettingsState';
import {
  AGENT_PERMISSIONS_SEARCH,
  agentPermissionsSearchParams,
} from '../core/settings-link';

/**
 * Opens Settings → Agents with `agentId`'s permissions expanded: beside the
 * conversation on desktop, so the card that linked there stays in view. The
 * page the person clicked from (the conversation) rides along as `returnTo`
 * for "Back to conversation".
 */
export function useOpenAgentPermissions() {
  const settings = useSettingsState();
  return (agentId: string) =>
    settings.openSettingsInSplit('Agents', {
      search: {
        [AGENT_PERMISSIONS_SEARCH.namespace]: agentPermissionsSearchParams(
          agentId,
          `${window.location.pathname}${window.location.search}`
        ),
      },
    });
}

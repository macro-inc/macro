import { requestAgentPermissions } from '@app/features/settings/agentSettingsState';
import { useSettingsState } from '@core/constant/SettingsState';
import {
  AGENT_PERMISSIONS_SEARCH,
  agentPermissionsSearchParams,
} from '../core/settings-link';

export type OpenAgentPermissionsOptions = {
  /**
   * The app path of the conversation the person came from (e.g.
   * `/app/chat/<id>`): the page then offers "← Back to conversation".
   */
  returnTo?: string;
};

/**
 * Opens Settings → Agents with `agentId`'s permissions expanded: beside the
 * conversation on desktop, so the card that linked there stays in view; the
 * settings sheet on phones. Call the hook in a component body and the
 * returned `openAgentPermissions(agentId, { returnTo })` from handlers.
 */
/** Where the person is now, for the settings page's way back. */
export function currentAppPath(): string {
  return `${window.location.pathname}${window.location.search}`;
}

export function useOpenAgentPermissions() {
  const settings = useSettingsState();
  return function openAgentPermissions(
    agentId: string,
    options?: OpenAgentPermissionsOptions
  ) {
    requestAgentPermissions(agentId, options?.returnTo);
    settings.openSettingsInSplit('Agents', {
      search: {
        [AGENT_PERMISSIONS_SEARCH.namespace]: agentPermissionsSearchParams(
          agentId,
          options
        ),
      },
    });
  };
}

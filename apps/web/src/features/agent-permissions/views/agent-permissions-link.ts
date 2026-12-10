import { createSearchParams } from '@app/lib/split-router';
import { PaneContext } from '@app/lib/split-router/solid/context';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSettingsState } from '@core/constant/SettingsState';
import { isMobile } from '@core/mobile/isMobile';
import { useNavigate } from '@solidjs/router';
import { type Accessor, useContext } from 'solid-js';
import { AGENT_PERMISSIONS_SEARCH, safeReturnTo } from '../core/settings-link';

/** A request to show one agent's permissions, from a link. */
export type AgentPermissionsLink = { agentId: string; returnTo?: string };

/**
 * The settings pane's `agent-permissions` search namespace (chat's "Edit
 * permissions" link), or undefined outside a pane (the mobile settings
 * sheet gets the same request through `requestAgentPermissions`).
 */
export function useAgentPermissionsSearchLink(): Accessor<
  AgentPermissionsLink | undefined
> {
  if (!useContext(PaneContext)) return () => undefined;
  const [search] = createSearchParams(AGENT_PERMISSIONS_SEARCH);
  return () => {
    if (search.permissions !== 'open' || !search.agent) return undefined;
    const returnTo = safeReturnTo(search.returnTo);
    return { agentId: search.agent, ...(returnTo ? { returnTo } : {}) };
  };
}

/**
 * "← Back to conversation": closes settings when the conversation is still
 * on screen (beside it, or under the phone's settings sheet), else goes back
 * to the conversation's path in this pane.
 */
export function useBackToConversation() {
  const settings = useSettingsState();
  const navigate = useNavigate();
  return (returnTo: string) => {
    const splits = globalSplitManager()?.splits().length ?? 1;
    if (isMobile() || splits > 1) {
      settings.closeSettings();
      return;
    }
    navigate(returnTo);
  };
}

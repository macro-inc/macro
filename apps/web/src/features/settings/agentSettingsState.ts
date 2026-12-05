import { createSignal } from 'solid-js';

/**
 * Asks the Agents settings page to open one agent's editor, or the create
 * form with a machine already chosen under Where it runs.
 */
export type AgentSettingsRequest =
  | { id: number; type: 'edit'; agentId: string }
  | { id: number; type: 'create'; harnessId: string }
  | { id: number; type: 'permissions'; agentId: string; returnTo?: string };

const [agentSettingsRequest, setAgentSettingsRequest] =
  createSignal<AgentSettingsRequest>();
let nextRequestId = 0;

export { agentSettingsRequest };

export function requestAgentDetail(agentId: string) {
  setAgentSettingsRequest({ id: ++nextRequestId, type: 'edit', agentId });
}

/** Opens the create form with `harnessId` as the machine it runs on. */
export function requestCreateAgent(harnessId: string) {
  setAgentSettingsRequest({ id: ++nextRequestId, type: 'create', harnessId });
}

/**
 * Opens one agent's permissions on the Agents page (behind
 * `enable-agent-permissions`). The settings URL carries the same request on
 * desktop; this reaches the mobile settings sheet, which has no URL.
 */
export function requestAgentPermissions(agentId: string, returnTo?: string) {
  setAgentSettingsRequest({
    id: ++nextRequestId,
    type: 'permissions',
    agentId,
    ...(returnTo ? { returnTo } : {}),
  });
}

export function consumeAgentSettingsRequest(id: number) {
  if (agentSettingsRequest()?.id === id) setAgentSettingsRequest(undefined);
}

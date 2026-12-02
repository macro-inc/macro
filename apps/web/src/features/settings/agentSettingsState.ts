import { createSignal } from 'solid-js';

/** What a shorter create form already holds when it hands over to the page. */
export type AgentCreateDraft = {
  name: string;
  instructions: string;
  avatarUrl?: string;
  share: 'Private' | 'Team';
  /** `selected` opens the page on picking specific apps. */
  apps: 'owner_connections' | 'selected';
};

/**
 * Asks the Agents settings page to open one agent's editor, or the create
 * form with a machine already chosen under Where it runs.
 */
export type AgentSettingsRequest =
  | { id: number; type: 'edit'; agentId: string }
  | { id: number; type: 'create'; harnessId: string; draft?: AgentCreateDraft };

const [agentSettingsRequest, setAgentSettingsRequest] =
  createSignal<AgentSettingsRequest>();
let nextRequestId = 0;

export { agentSettingsRequest };

export function requestAgentDetail(agentId: string) {
  setAgentSettingsRequest({ id: ++nextRequestId, type: 'edit', agentId });
}

/**
 * Opens the create form with `harnessId` as the machine it runs on, starting
 * from `draft` when another form already collected part of the agent.
 */
export function requestCreateAgent(
  harnessId: string,
  draft?: AgentCreateDraft
) {
  setAgentSettingsRequest({
    id: ++nextRequestId,
    type: 'create',
    harnessId,
    draft,
  });
}

export function consumeAgentSettingsRequest(id: number) {
  if (agentSettingsRequest()?.id === id) setAgentSettingsRequest(undefined);
}

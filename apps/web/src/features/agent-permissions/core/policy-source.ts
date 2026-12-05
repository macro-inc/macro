/**
 * Where an agent's permissions come from: another agent's policy, followed by
 * reference (its changes apply here), or a policy of its own. Pure.
 */

import type { AgentPolicy } from './model';
import type { TableEntry } from './policy-table';

/** Macro's two bot ids: the policy API answers for the second. */
export type MacroIds = { persona: string; agent: string };

/**
 * The id the policy API knows an agent by: Macro's persona row (the old bot
 * id the Agents page lists) resolves to the new Macro bot.
 */
export function policyAgentId(agentId: string, macro: MacroIds): string {
  return agentId === macro.persona ? macro.agent : agentId;
}

/** Whether two agent ids name the same agent for permissions. */
export function sameAgent(a: string, b: string, macro: MacroIds): boolean {
  return policyAgentId(a, macro) === policyAgentId(b, macro);
}

/** An existing agent's permissions, as settings shows them. */
export type PolicySource =
  | { mode: 'follow'; agentId: string }
  | { mode: 'own'; sharedWith: string[] };

/**
 * `follow` when the agent shares a policy another agent had first (the
 * server's `followsAgentId`); else `own`, listing who else uses it, whose
 * permissions change with it.
 */
export function policySource(
  policy: Pick<AgentPolicy, 'followsAgentId' | 'sharedWith'>
): PolicySource {
  if (policy.followsAgentId) {
    return { mode: 'follow', agentId: policy.followsAgentId };
  }
  return { mode: 'own', sharedWith: [...policy.sharedWith] };
}

/** The new-agent form's Permissions choice. */
export type NewAgentPermissions =
  | { mode: 'follow'; agentId: string }
  | { mode: 'own'; entries: TableEntry[] };

/** One call that gives a just-created agent its permissions. */
export type NewAgentPolicyCall =
  | { type: 'follow'; agentId: string; followAgentId: string }
  | { type: 'set-entries'; agentId: string; set: TableEntry[] };

/**
 * The call a new agent's permissions take once the agent exists: follow the
 * chosen agent (`PUT /agents/{id}/policy { followAgentId }`), or fill its own
 * empty policy with the draft (`PUT /policies/{policyId}/entries`, after the
 * agent's first read makes that policy). An own draft with no entries needs
 * no call: the empty policy already is it.
 */
export function newAgentPolicyCall(
  agentId: string,
  choice: NewAgentPermissions,
  macro: MacroIds
): NewAgentPolicyCall | undefined {
  if (choice.mode === 'follow') {
    return {
      type: 'follow',
      agentId,
      followAgentId: policyAgentId(choice.agentId, macro),
    };
  }
  if (choice.entries.length === 0) return undefined;
  return { type: 'set-entries', agentId, set: choice.entries };
}

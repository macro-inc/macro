import type { NewAgentPolicyCall } from '../core/policy-source';
import { type AgentPolicyClient, agentPolicyClient } from './policy-client';

/**
 * Gives a just-created agent the permissions its form chose. A plain async
 * function (it runs after the create call, where hooks can't): pass the
 * client to test it.
 */
export async function applyNewAgentPolicy(
  call: NewAgentPolicyCall,
  client: Pick<
    AgentPolicyClient,
    'get' | 'putEntries' | 'choose'
  > = agentPolicyClient
): Promise<boolean> {
  if (call.type === 'follow') {
    const followed = await client.choose(call.agentId, {
      followAgentId: call.followAgentId,
    });
    return followed.isOk();
  }
  const policy = await client.get(call.agentId);
  if (policy.isErr()) return false;
  const saved = await client.putEntries(policy.value.policyId, {
    set: call.set,
    clear: [],
  });
  return saved.isOk();
}

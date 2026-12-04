/**
 * The person's policy API (agent_permissions, base `/agent-permissions` on the
 * agent harness). Hand-written against the contract until the harness's
 * OpenAPI generates it: swap these two functions for the generated client.
 */

import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import type { TraceContext } from '@macro-inc/observability';
import { err, ok, type Result } from 'neverthrow';
import type {
  AgentPolicy,
  PermissionState,
  PermissionTarget,
} from '../core/model';
import { parseAgentPolicy } from './wire';

const BASE = `${SERVER_HOSTS['agent-harness']}/agent-permissions`;

/** The answer didn't have the policy's shape. */
export const POLICY_UNREADABLE = 'POLICY_UNREADABLE';

export type PolicyEntriesUpdate = {
  set: { target: PermissionTarget; state: PermissionState }[];
  clear: PermissionTarget[];
};

type PolicyResult = Result<AgentPolicy, ResultError<string>[]>;

function decoded(
  result: Result<ObjectLike, ResultError<string>[]>
): PolicyResult {
  if (result.isErr()) return err(result.error);
  const policy = parseAgentPolicy(result.value);
  return policy
    ? ok(policy)
    : err([{ code: POLICY_UNREADABLE, message: 'Unexpected policy response' }]);
}

export const agentPolicyClient = {
  /** `GET /agent-permissions/agents/{agentId}`: the agent's policy entries. */
  async get(agentId: string): Promise<PolicyResult> {
    return decoded(
      await fetchWithToken<ObjectLike>(
        `${BASE}/agents/${encodeURIComponent(agentId)}`
      )
    );
  },

  /**
   * `PUT /agent-permissions/policies/{policyId}/entries`: sets and clears
   * entries as the person, answering the policy after the change.
   */
  async putEntries(
    policyId: string,
    update: PolicyEntriesUpdate,
    trace?: TraceContext
  ): Promise<PolicyResult> {
    return decoded(
      await fetchWithToken<ObjectLike>(
        `${BASE}/policies/${encodeURIComponent(policyId)}/entries`,
        {
          method: 'PUT',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(update),
          retry: { maxTries: 1 },
          trace: { parentSpan: trace },
        }
      )
    );
  },
};

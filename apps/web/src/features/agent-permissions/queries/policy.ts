import { beginInteraction } from '@app/observability/flow';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type {
  AgentPolicy,
  PermissionState,
  PermissionTarget,
} from '../core/model';
import { agentPermissionsKeys } from './keys';
import { agentPolicyClient } from './policy-client';

function agentPolicyQueryOptions(agentId: string, enabled: boolean) {
  return queryOptions({
    queryKey: agentPermissionsKeys.agentPolicy(agentId).queryKey,
    queryFn: () => throwOnErr(() => agentPolicyClient.get(agentId)),
    enabled: enabled && agentId !== '',
    retry: false,
  });
}

/** An agent's live policy, for cards that compare against it. */
export function useAgentPolicyQuery(
  agentId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => agentPolicyQueryOptions(agentId(), enabled()));
}

export type ApplyPolicyEntries = {
  agentId: string;
  policyId: string;
  set: { target: PermissionTarget; state: PermissionState }[];
};

async function applyPolicyEntries(
  variables: ApplyPolicyEntries
): Promise<AgentPolicy> {
  const interaction = beginInteraction('agent_permissions.apply_proposal', {
    attributes: {
      'agent_permissions.policy_id': variables.policyId,
      'agent_permissions.entries': variables.set.length,
    },
  });
  try {
    return await throwOnErr(() =>
      agentPolicyClient.putEntries(
        variables.policyId,
        { set: variables.set, clear: [] },
        interaction.span
      )
    );
  } finally {
    interaction.end();
  }
}

const APPLY_POLICY_ENTRIES_OPTIONS = {
  mutationFn: applyPolicyEntries,
  onSuccess: (policy: AgentPolicy, variables: ApplyPolicyEntries) => {
    queryClient.setQueryData(
      agentPermissionsKeys.agentPolicy(variables.agentId).queryKey,
      policy
    );
  },
};

/** The person applies entries to a policy (an agent's proposal, accepted). */
export function useApplyPolicyEntriesMutation() {
  return useMutation(() => APPLY_POLICY_ENTRIES_OPTIONS);
}

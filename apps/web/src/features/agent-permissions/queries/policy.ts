import { beginInteraction } from '@app/observability/flow';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type {
  AgentPolicy,
  PermissionState,
  PermissionTarget,
  PolicyEntry,
} from '../core/model';
import { applyUpdate, type EntriesUpdate } from '../core/policy-table';
import { agentPermissionsKeys } from './keys';
import { agentPolicyClient, type PolicyEntries } from './policy-client';

function agentPolicyQueryOptions(agentId: string, enabled: boolean) {
  return queryOptions({
    queryKey: agentPermissionsKeys.agentPolicy(agentId).queryKey,
    queryFn: () => throwOnErr(() => agentPolicyClient.get(agentId)),
    enabled: enabled && agentId !== '',
    retry: false,
  });
}

/** An agent's live policy, for cards and settings that show or compare it. */
export function useAgentPolicyQuery(
  agentId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => agentPolicyQueryOptions(agentId(), enabled()));
}

function catalogQueryOptions(enabled: boolean) {
  return queryOptions({
    queryKey: agentPermissionsKeys.catalog.queryKey,
    queryFn: () => throwOnErr(() => agentPolicyClient.catalog()),
    enabled,
    // The catalog changes only with a deploy.
    staleTime: 60 * 60 * 1000,
  });
}

/** The entities and methods a policy can name. */
export function usePermissionCatalogQuery(enabled: Accessor<boolean>) {
  return useQuery(() => catalogQueryOptions(enabled()));
}

/** Every cached agent policy on `policyId` (agents share policies). */
function cachedPoliciesOn(policyId: string) {
  return queryClient
    .getQueriesData<AgentPolicy>({
      queryKey: agentPermissionsKeys.agentPolicy._def,
    })
    .filter(([, policy]) => policy?.policyId === policyId);
}

function writeEntries(policyId: string, entries: PolicyEntry[]) {
  for (const [key, policy] of cachedPoliciesOn(policyId)) {
    if (policy) queryClient.setQueryData(key, { ...policy, entries });
  }
}

export type EditPolicyEntries = {
  agentId: string;
  policyId: string;
  update: EntriesUpdate;
};

async function editPolicyEntries(
  variables: EditPolicyEntries
): Promise<PolicyEntries> {
  const interaction = beginInteraction('agent_permissions.edit_policy', {
    attributes: {
      'agent_permissions.policy_id': variables.policyId,
      'agent_permissions.set': variables.update.set.length,
      'agent_permissions.clear': variables.update.clear.length,
    },
  });
  try {
    return await throwOnErr(() =>
      agentPolicyClient.putEntries(
        variables.policyId,
        variables.update,
        interaction.span
      )
    );
  } finally {
    interaction.end();
  }
}

type EditContext = { previous: [readonly unknown[], AgentPolicy][] };

const EDIT_POLICY_ENTRIES_OPTIONS = {
  mutationFn: editPolicyEntries,
  // Show the change at once on every agent sharing the policy; the
  // server's entries replace it, or the snapshot comes back on failure.
  onMutate: async (variables: EditPolicyEntries): Promise<EditContext> => {
    await queryClient.cancelQueries({
      queryKey: agentPermissionsKeys.agentPolicy._def,
    });
    const previous = cachedPoliciesOn(variables.policyId).flatMap(
      ([key, policy]): [readonly unknown[], AgentPolicy][] =>
        policy ? [[key, policy]] : []
    );
    const updatedAt = new Date().toISOString();
    for (const [key, policy] of previous) {
      queryClient.setQueryData(key, {
        ...policy,
        entries: applyUpdate(policy.entries, variables.update, (entry) => ({
          ...entry,
          setBy: 'person' as const,
          updatedAt,
        })),
      });
    }
    return { previous };
  },
  onError: (
    _error: unknown,
    _variables: EditPolicyEntries,
    context: EditContext | undefined
  ) => {
    for (const [key, policy] of context?.previous ?? []) {
      queryClient.setQueryData(key, policy);
    }
  },
  onSuccess: (result: PolicyEntries) => {
    writeEntries(result.policyId, result.entries);
  },
};

/** The person sets or clears entries of a policy from settings. */
export function useEditPolicyEntriesMutation() {
  return useMutation(() => EDIT_POLICY_ENTRIES_OPTIONS);
}

export type ApplyPolicyEntries = {
  agentId: string;
  policyId: string;
  set: { target: PermissionTarget; state: PermissionState }[];
};

async function applyPolicyEntries(
  variables: ApplyPolicyEntries
): Promise<PolicyEntries> {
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
  onSuccess: (result: PolicyEntries) => {
    writeEntries(result.policyId, result.entries);
  },
};

/** The person applies entries to a policy (an agent's proposal, accepted). */
export function useApplyPolicyEntriesMutation() {
  return useMutation(() => APPLY_POLICY_ENTRIES_OPTIONS);
}

export type ChoosePolicy = {
  agentId: string;
  choice: { followAgentId: string } | { own: true };
};

async function choosePolicy(variables: ChoosePolicy): Promise<AgentPolicy> {
  const interaction = beginInteraction('agent_permissions.choose_policy', {
    attributes: {
      'agent_permissions.agent_id': variables.agentId,
      'agent_permissions.choice': 'own' in variables.choice ? 'own' : 'follow',
    },
  });
  try {
    return await throwOnErr(() =>
      agentPolicyClient.choose(
        variables.agentId,
        variables.choice,
        interaction.span
      )
    );
  } finally {
    interaction.end();
  }
}

const CHOOSE_POLICY_OPTIONS = {
  mutationFn: choosePolicy,
  onSuccess: async (policy: AgentPolicy, variables: ChoosePolicy) => {
    queryClient.setQueryData(
      agentPermissionsKeys.agentPolicy(variables.agentId).queryKey,
      policy
    );
    // Who shares which policy changed for the others too.
    await queryClient.invalidateQueries({
      queryKey: agentPermissionsKeys.agentPolicy._def,
      predicate: (query) =>
        query.queryKey[2] !== undefined &&
        query.queryKey[2] !== variables.agentId,
    });
  },
};

/** Follow another agent's permissions, or switch to a copy of its own. */
export function useChoosePolicyMutation() {
  return useMutation(() => CHOOSE_POLICY_OPTIONS);
}

/** Drop cached policies after agents were created or followed elsewhere. */
export async function refreshAgentPolicies() {
  await queryClient.invalidateQueries({
    queryKey: agentPermissionsKeys.agentPolicy._def,
  });
}

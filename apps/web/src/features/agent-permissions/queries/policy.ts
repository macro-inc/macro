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
import {
  type EditPolicyEntries,
  editPolicyEntriesCallbacks,
  writeEntries,
} from './policy-cache';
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

/** The person sets or clears entries of a policy from settings. */
export function useEditPolicyEntriesMutation() {
  // Built here, not at import: tests swap `queryClient` after modules load.
  const options = {
    mutationFn: editPolicyEntries,
    ...editPolicyEntriesCallbacks(queryClient),
  };
  return useMutation(() => options);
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
    writeEntries(queryClient, result.policyId, result.entries);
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

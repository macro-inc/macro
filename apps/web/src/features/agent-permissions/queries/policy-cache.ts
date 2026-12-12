import type { QueryClient } from '@tanstack/solid-query';
import type { AgentPolicy, PolicyEntry } from '../core/model';
import {
  applyUpdate,
  type EntriesUpdate,
  undoUpdate,
} from '../core/policy-table';
import { agentPermissionsKeys } from './keys';
import type { PolicyEntries } from './policy-client';

export type EditPolicyEntries = {
  agentId: string;
  policyId: string;
  update: EntriesUpdate;
};

type EditContext = { previous: [readonly unknown[], AgentPolicy][] };

/** Every cached agent policy on `policyId` (agents share policies). */
function cachedPoliciesOn(client: QueryClient, policyId: string) {
  return client
    .getQueriesData<AgentPolicy>({
      queryKey: agentPermissionsKeys.agentPolicy._def,
    })
    .filter(([, policy]) => policy?.policyId === policyId);
}

/** Puts the server's entries on every cached agent policy on `policyId`. */
export function writeEntries(
  client: QueryClient,
  policyId: string,
  entries: PolicyEntry[]
) {
  for (const [key, policy] of cachedPoliciesOn(client, policyId)) {
    if (policy) client.setQueryData(key, { ...policy, entries });
  }
}

/**
 * The cache side of a settings edit: show the change at once on every agent
 * sharing the policy; the server's entries replace it, and a failure takes
 * back only the targets this edit named (another edit may have saved since).
 */
export function editPolicyEntriesCallbacks(client: QueryClient) {
  return {
    onMutate: async (variables: EditPolicyEntries): Promise<EditContext> => {
      await client.cancelQueries({
        queryKey: agentPermissionsKeys.agentPolicy._def,
      });
      const previous = cachedPoliciesOn(client, variables.policyId).flatMap(
        ([key, policy]): [readonly unknown[], AgentPolicy][] =>
          policy ? [[key, policy]] : []
      );
      const updatedAt = new Date().toISOString();
      for (const [key, policy] of previous) {
        client.setQueryData(key, {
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
      variables: EditPolicyEntries,
      context: EditContext | undefined
    ) => {
      for (const [key, before] of context?.previous ?? []) {
        const current = client.getQueryData<AgentPolicy>(key);
        if (!current) continue;
        client.setQueryData(key, {
          ...current,
          entries: undoUpdate(
            current.entries,
            before.entries,
            variables.update
          ),
        });
      }
    },
    onSuccess: (result: PolicyEntries) => {
      writeEntries(client, result.policyId, result.entries);
    },
  };
}

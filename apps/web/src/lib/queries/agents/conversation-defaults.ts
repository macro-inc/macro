import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import {
  type AgentDefaultsBody,
  agentHarnessServiceClient,
} from '@service-agent-harness/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import { agentKeys } from './keys';

const conversationDefaultsQueryOptions = queryOptions({
  queryKey: agentKeys.conversationDefaults.queryKey,
  queryFn: async () =>
    throwOnErr(async () => await agentHarnessServiceClient.getAgentDefaults()),
});

/** The agent and model the user's new conversations start on, per mode. */
export function useConversationDefaultsQuery(enabled: () => boolean) {
  return useQuery(() => ({
    ...conversationDefaultsQueryOptions,
    enabled: enabled(),
  }));
}

/** Replaces both modes' defaults optimistically and rolls back if the save fails. */
export function useSetConversationDefaultsMutation() {
  return useMutation(() => ({
    mutationFn: async (defaults: AgentDefaultsBody) =>
      throwOnErr(
        async () => await agentHarnessServiceClient.setAgentDefaults(defaults)
      ),
    onMutate: async (defaults: AgentDefaultsBody) => {
      await queryClient.cancelQueries({
        queryKey: agentKeys.conversationDefaults.queryKey,
      });
      const previous = queryClient.getQueryData<AgentDefaultsBody>(
        agentKeys.conversationDefaults.queryKey
      );
      queryClient.setQueryData<AgentDefaultsBody>(
        agentKeys.conversationDefaults.queryKey,
        defaults
      );
      return { previous };
    },
    onError: (_error, _defaults, context) => {
      if (context?.previous === undefined) return;
      queryClient.setQueryData(
        agentKeys.conversationDefaults.queryKey,
        context.previous
      );
    },
    onSettled: () => {
      queryClient.invalidateQueries({
        queryKey: agentKeys.conversationDefaults.queryKey,
      });
    },
  }));
}

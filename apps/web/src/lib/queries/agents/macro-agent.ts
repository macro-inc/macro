import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { MacroAgentSettings } from '@service-storage/generated/schemas/macroAgentSettings';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import { agentKeys } from './keys';

const macroAgentQueryOptions = queryOptions({
  queryKey: agentKeys.macro.queryKey,
  queryFn: async () =>
    throwOnErr(async () => await storageServiceClient.getMacroAgent()),
});

/**
 * The built-in Macro agent as the viewer's team set it up: its default
 * instructions, and whether the viewer may change them (any team member).
 */
export function useMacroAgentQuery() {
  return useQuery(() => macroAgentQueryOptions);
}

/**
 * Replaces the team's default instructions for Macro. Empty text clears them.
 * The saved settings replace the cached ones.
 */
export function useUpdateMacroAgentMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: async (instructions: string) =>
      throwOnErr(
        async () =>
          await storageServiceClient.updateMacroAgent({ instructions })
      ),
    onSuccess: (settings: MacroAgentSettings) => {
      queryClient.setQueryData(agentKeys.macro.queryKey, settings);
    },
    onError: (error) => console.error('failed to update Macro', error),
  }));
}

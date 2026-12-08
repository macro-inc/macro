import { throwOnErr } from '@core/util/result';
import type { CrmStageInput } from '@service-storage/generated/schemas/crmStageInput';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { DefaultStagesSource } from '../context/crm-sources';
import type { CrmQueryDependencies } from './dependencies';
import { CRM_TEAM_SETTINGS_QUERY_KEY } from './team-config';

export const CRM_DEFAULT_STAGES_QUERY_KEY = ['crm', 'default-stages'] as const;

function defaultStagesQueryOptions(deps: CrmQueryDependencies) {
  return queryOptions({
    queryKey: CRM_DEFAULT_STAGES_QUERY_KEY,
    queryFn: async () =>
      await throwOnErr(() => deps.storage.getCrmTeamStages()),
  });
}

/** The stages the team's new pipelines start with, from CRM settings. */
export function useCrmDefaultStages(
  deps: CrmQueryDependencies
): DefaultStagesSource {
  const query = useQuery(
    () => defaultStagesQueryOptions(deps),
    () => deps.client
  );
  // With no data, `data` is not read: that read would suspend the whole
  // settings page instead of letting this section show its own loading.
  const loaded = () =>
    query.isPending || query.isLoadingError ? undefined : query.data;
  return {
    stages: () => loaded()?.stages ?? [],
    isCustomized: () => loaded()?.customized ?? false,
    isLoading: () => query.isPending,
    isError: () => query.isLoadingError,
    retry: async () => {
      await query.refetch();
    },
  };
}

function invalidateStageReaders(deps: CrmQueryDependencies) {
  return Promise.all([
    deps.client.invalidateQueries({ queryKey: CRM_DEFAULT_STAGES_QUERY_KEY }),
    // A removed stage leaves the team's closed stages.
    deps.client.invalidateQueries({ queryKey: CRM_TEAM_SETTINGS_QUERY_KEY }),
  ]);
}

export function useReplaceCrmStagesMutation(deps: CrmQueryDependencies) {
  return useMutation(
    () => ({
      mutationFn: (stages: CrmStageInput[]) =>
        throwOnErr(() => deps.storage.replaceCrmTeamStages({ stages })),
      onSuccess: () => invalidateStageReaders(deps),
      onError: (error: Error) => {
        console.error('Failed to update default stages', error);
        deps.feedback.failure('Failed to update default stages');
      },
    }),
    () => deps.client
  );
}

export function useResetCrmStagesMutation(deps: CrmQueryDependencies) {
  return useMutation(
    () => ({
      mutationFn: () => throwOnErr(() => deps.storage.resetCrmTeamStages()),
      onSuccess: () => invalidateStageReaders(deps),
      onError: (error: Error) => {
        console.error('Failed to reset default stages', error);
        deps.feedback.failure('Failed to reset default stages');
      },
    }),
    () => deps.client
  );
}

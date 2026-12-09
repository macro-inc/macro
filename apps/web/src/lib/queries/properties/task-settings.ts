import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { propertiesServiceClient } from '@service-properties/client';
import type { PatchTaskSettingsRequest } from '@service-properties/generated/schemas/patchTaskSettingsRequest';
import type { TaskSettings } from '@service-properties/generated/schemas/taskSettings';
import {
  acknowledgeGraphqlRestWrite,
  getGraphqlCacheHost,
} from '@service-storage/graphql-soup';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
  type QueryAccount,
} from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { queryClient } from '../client';
import { publishTaskPolicyChange } from './task-policy-changes';

const taskSettingsKey = (account: QueryAccount | undefined) =>
  ['task-settings', account?.userId, account?.session] as const;

function taskSettingsOptions(
  captured: QueryAccount | undefined,
  readId: string
) {
  return queryOptions({
    queryKey: [...taskSettingsKey(captured), readId],
    enabled: !!captured,
    staleTime: 0,
    gcTime: 0,
    queryFn: async () => {
      assertQueryAccount(captured);
      const result = await throwOnErr(() =>
        propertiesServiceClient.getTaskSettings()
      );
      assertQueryAccount(captured);
      return result;
    },
  });
}

/** Each settings view reads its own current controller instead of reusing old permissions. */
export function useTaskSettingsQuery() {
  const account = useQueryAccount();
  const readId = crypto.randomUUID();
  return useQuery(() => taskSettingsOptions(account(), readId));
}

/** Scope and account snapshots prevent delayed writes from selecting another controller. */
export function usePatchTaskSettingsMutation() {
  const account = useQueryAccount();
  return useMutation(() => ({
    meta: { queryAccount: account() },
    mutationFn: async (request: PatchTaskSettingsRequest, context) => {
      const captured = mutationQueryAccount(context);
      assertQueryAccount(captured);
      const result = await throwOnErr(() =>
        propertiesServiceClient.patchTaskSettings(request)
      );
      assertQueryAccount(captured);
      return result;
    },
    onSuccess: (data, _request, _result, context) => {
      const captured = mutationQueryAccount(context);
      if (!isCurrentQueryAccount(captured)) return;
      queryClient.setQueriesData<TaskSettings>(
        { queryKey: taskSettingsKey(captured) },
        data
      );
    },
    onError: (_error, _request, _result, context) => {
      if (!isCurrentQueryAccount(mutationQueryAccount(context))) return;
      toast.failure(t('settingsTasks.saveFailed'));
    },
    onSettled: (_data, _error, _request, _result, context) => {
      const captured = mutationQueryAccount(context);
      if (!isCurrentQueryAccount(captured)) return;
      // A lost response can still mean the policy write committed.
      const host = getGraphqlCacheHost();
      if (host) acknowledgeGraphqlRestWrite(host);
      publishTaskPolicyChange(captured);
      fireAndForget(
        queryClient.invalidateQueries({ queryKey: taskSettingsKey(captured) }),
        'tasks-settings'
      );
    },
  }));
}

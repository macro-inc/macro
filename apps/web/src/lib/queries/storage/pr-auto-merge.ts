import { prMergeOptionsQueryKey } from '@app/features/block-pr/data/keys';
import { prMergeOptionsQueryOptions } from '@app/features/block-pr/data/merge-options';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import type { Telemetry } from '@macro-inc/observability';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { queryClient } from '@queries/client';
import { authServiceClient } from '@service-auth/client';
import type {
  GithubPullRequestMergeOptions,
  SetGithubPullRequestAutoMergeRequest,
} from '@service-auth/generated/schemas';
import {
  type MutationFunctionContext,
  type QueryClient,
  useMutation,
} from '@tanstack/solid-query';
import { invalidateActivePrDetail } from './pr-detail-sync';
import { rememberMergeOperation } from './pr-merge-progress';

export type SetGithubPullRequestAutoMergeInput = {
  id: string;
  request: SetGithubPullRequestAutoMergeRequest;
  traceContext: ReturnType<typeof Telemetry.captureContext>;
};

function prAutoMergeMutationOptions(
  client: QueryClient,
  account: QueryAccount | undefined
) {
  return {
    meta: { queryAccount: account },
    onMutate: async (
      input: SetGithubPullRequestAutoMergeInput,
      context: MutationFunctionContext
    ) => {
      assertQueryAccount(mutationQueryAccount(context));
      await client.cancelQueries({
        queryKey: prMergeOptionsQueryKey(input.id),
      });
    },
    mutationFn: (
      input: SetGithubPullRequestAutoMergeInput,
      context: MutationFunctionContext
    ) => {
      assertQueryAccount(mutationQueryAccount(context));
      return input.traceContext.run(() =>
        throwOnErr(() =>
          authServiceClient.setGithubPullRequestAutoMerge(input.request)
        )
      );
    },
    onSuccess: async (
      response: GithubPullRequestMergeOptions,
      input: SetGithubPullRequestAutoMergeInput,
      _result: unknown,
      context: MutationFunctionContext
    ) => {
      const owner = mutationQueryAccount(context);
      if (!isCurrentQueryAccount(owner)) return;
      // Retain accepted work before any optional refresh can fail.
      if (response.mergeRequest) {
        rememberMergeOperation(
          { ...input.request, foreignEntityId: input.id },
          response.mergeRequest,
          'queue',
          owner,
          input.traceContext
        );
        fireAndForget(
          invalidateActivePrDetail(client, input.id),
          'pr-stack-queue-refresh'
        );
        return;
      }
      // A push can start a read during the write. Cancel that read before publishing
      // the confirmed mutation result, and retain the captured PR after navigation.
      await client.cancelQueries({
        queryKey: prMergeOptionsQueryKey(input.id),
      });
      if (!isCurrentQueryAccount(owner)) return;
      client.setQueryData(
        prMergeOptionsQueryOptions(input.id, input.request).queryKey,
        response
      );
      fireAndForget(
        invalidateActivePrDetail(client, input.id),
        'pr-auto-merge-refresh'
      );
    },
    onError: (
      _error: unknown,
      input: SetGithubPullRequestAutoMergeInput,
      _result: unknown,
      context: MutationFunctionContext
    ) => {
      if (!isCurrentQueryAccount(mutationQueryAccount(context))) return;
      fireAndForget(
        client.invalidateQueries({
          queryKey: prMergeOptionsQueryKey(input.id),
        }),
        'pr-merge-options-refresh'
      );
    },
  };
}

export function useSetGithubPullRequestAutoMergeMutation() {
  const account = useQueryAccount();
  return useMutation(
    () => prAutoMergeMutationOptions(queryClient, account()),
    () => queryClient
  );
}

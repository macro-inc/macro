import { prMergeOptionsQueryKey } from '@app/features/block-pr/data/keys';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import type { Telemetry } from '@macro-inc/observability';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
import { queryClient } from '@queries/client';
import { authServiceClient } from '@service-auth/client';
import type {
  GithubPullRequestMergeOptions,
  SetGithubPullRequestAutoMergeRequest,
} from '@service-auth/generated/schemas';
import { type QueryClient, useMutation } from '@tanstack/solid-query';
import { invalidateActivePrGithubQueries } from './pr-detail-sync';
import { rememberMergeOperation } from './pr-merge-progress';

export type SetGithubPullRequestAutoMergeInput = {
  id: string;
  request: SetGithubPullRequestAutoMergeRequest;
  traceContext: ReturnType<typeof Telemetry.captureContext>;
  queryAccount: QueryAccount;
};

export function prAutoMergeMutationOptions(client: QueryClient) {
  return {
    onMutate: async (input: SetGithubPullRequestAutoMergeInput) => {
      assertQueryAccount(input.queryAccount);
      await client.cancelQueries({
        queryKey: prMergeOptionsQueryKey(input.id),
      });
    },
    mutationFn: (input: SetGithubPullRequestAutoMergeInput) => {
      assertQueryAccount(input.queryAccount);
      return input.traceContext.run(() =>
        throwOnErr(() =>
          authServiceClient.setGithubPullRequestAutoMerge(input.request)
        )
      );
    },
    onSuccess: (
      response: GithubPullRequestMergeOptions,
      input: SetGithubPullRequestAutoMergeInput
    ) => {
      if (!isCurrentQueryAccount(input.queryAccount)) return;
      // This is the accepted operation handle, not an optimistic PR record.
      if (response.mergeRequest) {
        rememberMergeOperation(
          { ...input.request, foreignEntityId: input.id },
          response.mergeRequest,
          'queue',
          input.queryAccount,
          input.traceContext
        );
      }
    },
    onSettled: (
      _response: unknown,
      _error: unknown,
      input: SetGithubPullRequestAutoMergeInput
    ) => {
      if (!isCurrentQueryAccount(input.queryAccount)) return;
      // A response can arrive before the webhook or after a write succeeded but
      // its confirmation failed. Re-read GitHub without authoring PR state.
      fireAndForget(
        invalidateActivePrGithubQueries(client, input.id, () =>
          isCurrentQueryAccount(input.queryAccount)
        ),
        'pr-auto-merge-refresh'
      );
    },
  };
}

export function useSetGithubPullRequestAutoMergeMutation() {
  return useMutation(
    () => prAutoMergeMutationOptions(queryClient),
    () => queryClient
  );
}

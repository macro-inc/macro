import { throwOnErr } from '@core/util/result';
import type { Telemetry } from '@macro-inc/observability';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
} from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { queryClient } from '@queries/client';
import { authServiceClient } from '@service-auth/client';
import type {
  MergeGithubPullRequestRequest,
  MergeGithubPullRequestResponse,
} from '@service-auth/generated/schemas';
import { useMutation } from '@tanstack/solid-query';
import { documentGithubPullRequestsKeys, pullRequestMentionKeys } from './keys';
import {
  type AcceptedMergeTarget,
  rememberMergeOperation,
} from './pr-merge-progress';

export type MergeGithubPullRequestInput = MergeGithubPullRequestRequest & {
  traceContext?: ReturnType<typeof Telemetry.captureContext>;
  target?: Pick<AcceptedMergeTarget, 'title' | 'foreignEntityId'>;
};

type UseMergeGithubPullRequestMutationOptions = {
  /** Runs after the shared caches are refreshed, for feature-owned ones. */
  onSuccess?: (
    response: MergeGithubPullRequestResponse,
    input: MergeGithubPullRequestInput
  ) => void;
};

/**
 * Refresh every cached view of pull requests after one was merged: mention
 * and chip lookups by id and GitHub key, and per-document PR lists. The
 * merge route patches the stored entity before answering, so a refetch
 * already sees it merged rather than waiting on GitHub's webhook.
 */
export function invalidateMergedPullRequestCaches(): void {
  queryClient.invalidateQueries({ queryKey: pullRequestMentionKeys._def });
  queryClient.invalidateQueries({
    queryKey: documentGithubPullRequestsKeys._def,
  });
}

/**
 * Merge a GitHub pull request as the signed-in user, with their own GitHub
 * grant. GitHub decides whether they may: a refusal rejects with GitHub's
 * message as the error text, so callers can show it as is.
 */
export function useMergeGithubPullRequestMutation(
  options?: UseMergeGithubPullRequestMutationOptions
) {
  const account = useQueryAccount();
  return useMutation(
    () => ({
      meta: { queryAccount: account() },
      mutationFn: (input: MergeGithubPullRequestInput, context) => {
        assertQueryAccount(mutationQueryAccount(context));
        const { traceContext, target: _target, ...request } = input;
        const send = () =>
          throwOnErr(() => authServiceClient.mergeGithubPullRequest(request));
        return traceContext ? traceContext.run(send) : send();
      },
      onSuccess: (response, input, _result, context) => {
        const owner = mutationQueryAccount(context);
        if (!isCurrentQueryAccount(owner)) return;
        rememberMergeOperation(
          {
            owner: input.owner,
            repo: input.repo,
            number: input.number,
            includeStack: input.includeStack,
            ...input.target,
          },
          response,
          'direct',
          owner,
          input.traceContext
        );
        if ((response.status ?? 'merged') === 'merged')
          invalidateMergedPullRequestCaches();
        options?.onSuccess?.(response, input);
      },
    }),
    () => queryClient
  );
}

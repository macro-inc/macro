import { t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import Eye from '@icon/system/regular/eye.svg';
import FileDashed from '@icon/system/regular/file-dashed.svg';
import GitMerge from '@icon/system/regular/git-merge.svg';
import XCircle from '@icon/system/regular/x-circle.svg';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { soupKeys } from '@queries/soup/keys';
import { useSetGithubPullRequestAutoMergeMutation } from '@queries/storage/pr-auto-merge';
import { useSetGithubPullRequestDraftMutation } from '@queries/storage/pr-draft';
import { useSetGithubPullRequestStateMutation } from '@queries/storage/pr-state';
import type {
  GithubMergeMethod,
  GithubPullRequestMergeability,
  GithubPullRequestMergeOptions,
  MergeGithubPullRequestResponse,
  SetGithubPullRequestAutoMergeRequest,
} from '@service-auth/generated/schemas';
import {
  type Accessor,
  type Component,
  createEffect,
  getOwner,
  type JSX,
  type Owner,
  on,
} from 'solid-js';
import { usePrMergeStatusQuery } from '../data/merge-status';
import {
  invalidatePrForeignEntity,
  type PrForeignEntityData,
} from '../data/queries';
import { prDisplayName } from '../util/prKey';
import {
  createMergePullRequestAction,
  type MergePullRequestTarget,
  pullRequestFailureMessage,
} from './create-merge-pull-request-action';
import { pullRequestReadyToMerge } from './pull-request-ready-to-merge';

export type PrActionKey =
  | 'merge'
  | 'ready-for-review'
  | 'convert-to-draft'
  | 'close'
  | 'reopen';

export type PrAction = {
  key: PrActionKey;
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  run: () => void;
  /** Why the action can't run yet; only Merge waits, on checks. */
  disabledReason?: string;
};

export type PrActions = {
  /** Every change the pull request offers now, in menu order. */
  all: Accessor<PrAction[]>;
  /** The header button's action: Merge, or Ready for review for a draft. */
  primary: Accessor<PrAction | undefined>;
  /** The rest, behind the header button's chevron. */
  secondary: Accessor<PrAction[]>;
  /** A change is in flight. */
  pending: Accessor<boolean>;
  mergeResult: Accessor<
    | {
        target: MergePullRequestTarget;
        response: MergeGithubPullRequestResponse;
      }
    | undefined
  >;
  mergeWhenReadyResult: Accessor<
    | {
        request: SetGithubPullRequestAutoMergeRequest;
        response: GithubPullRequestMergeOptions;
      }
    | undefined
  >;
  retryMergeStatus: () => Promise<unknown>;
  mergeWithMethod: (method: GithubMergeMethod) => Promise<void>;
  setMergeWhenReady: (
    enabled: boolean,
    method?: GithubMergeMethod,
    includeStack?: boolean
  ) => Promise<void>;
};

/**
 * A pull request's state changes, shared by its header button and "…" menu:
 * merge, draft state, and close or reopen. GitHub decides whether the
 * signed-in user may make a change and says why when it declines.
 */
export function createPrActions(
  detail: Accessor<PrForeignEntityData | undefined>,
  /** Asks before merging; the host supplies the dialog. */
  confirmMerge: (
    target: MergePullRequestTarget,
    owner: Owner | null
  ) => Promise<boolean>,
  mergeability: Accessor<GithubPullRequestMergeability | undefined> = () =>
    undefined
): PrActions {
  const owner = getOwner();
  // The routes patch the stored pull request first, so refetches see the
  // change: the detail itself and the lists showing it.
  const refresh = (id = detail()?.id) => {
    if (id) invalidatePrForeignEntity(id);
    queryClient.invalidateQueries({ queryKey: soupKeys.astItems._def });
  };
  let otherWriteRevision = 0;
  const setDraft = useSetGithubPullRequestDraftMutation();
  const setState = useSetGithubPullRequestStateMutation();
  const autoMerge = useSetGithubPullRequestAutoMergeMutation();
  const queueStatus = usePrMergeStatusQuery(
    () => {
      const result = autoMerge.data?.mergeRequest;
      const request = autoMerge.variables?.request;
      if (!request || result?.status !== 'pending') return undefined;
      return {
        owner: request.owner,
        repo: request.repo,
        number: request.number,
        uuid: result.uuid,
      };
    },
    () => autoMerge.variables?.traceContext
  );
  const queueResult = () =>
    queueStatus.isPending
      ? autoMerge.data?.mergeRequest
      : (queueStatus.data ?? autoMerge.data?.mergeRequest);
  let reportedQueueUuid: string | undefined;
  createEffect(
    on(
      () => (queueStatus.isPending ? undefined : queueStatus.data),
      (result) => {
        const accepted = autoMerge.data?.mergeRequest;
        const input = autoMerge.variables;
        if (
          !input ||
          accepted?.status !== 'pending' ||
          !result ||
          result.status === 'pending' ||
          reportedQueueUuid === accepted.uuid
        )
          return;
        reportedQueueUuid = accepted.uuid;
        refresh(input.id);
        if (result.status === 'failed') toast.failure(result.message);
      }
    )
  );
  const otherWritePending = () =>
    setDraft.isPending ||
    setState.isPending ||
    autoMerge.isPending ||
    queueResult()?.status === 'pending';
  const merge = createMergePullRequestAction({
    confirm: async (target) => {
      // A completed sibling write also supersedes the older confirmation intent.
      const revision = otherWriteRevision;
      const confirmed = await confirmMerge(target, owner);
      return confirmed && revision === otherWriteRevision;
    },
    onMerged: (target) => refresh(target.foreignEntityId),
    canMerge: (target) => {
      if (otherWritePending()) return false;
      const current = detail();
      if (
        !current ||
        current.id !== target.foreignEntityId ||
        current.prRef.owner !== target.owner ||
        current.prRef.repo !== target.repo ||
        current.prRef.number !== target.number
      )
        return false;
      return pullRequestReadyToMerge({
        status: current.pullRequest.status,
        draft: current.pullRequest.draft,
        checks: current.pullRequest.checks,
        mergeability: mergeability(),
      });
    },
  });
  const pending = () => merge.pending() || otherWritePending();

  const mergeCurrent = async (method?: GithubMergeMethod) => {
    const data = detail();
    if (!data || pending() || mergeability() === 'conflicting') return;
    if (
      !pullRequestReadyToMerge({
        status: data.pullRequest.status,
        draft: data.pullRequest.draft,
        checks: data.pullRequest.checks,
      })
    )
      return;
    await merge.merge(
      { ...data.prRef, title: data.pullRequest.name, foreignEntityId: data.id },
      method
    );
  };

  const setMergeWhenReady = async (
    enabled: boolean,
    method?: GithubMergeMethod,
    includeStack = false
  ) => {
    const data = detail();
    if (!data || pending() || data.pullRequest.status !== 'open') return;
    otherWriteRevision += 1;
    const operation = startUiOperation('pr.merge_when_ready', {
      attributes: {
        'foreign_entity.id': data.id,
        'pr.number': data.prRef.number,
        'pr.enabled': enabled,
        'pr.merge_method': method ?? 'default',
      },
    });
    try {
      await operation.run(() =>
        autoMerge.mutateAsync({
          id: data.id,
          request: {
            ...data.prRef,
            enabled,
            mergeMethod: method,
            ...(includeStack ? { includeStack: true } : {}),
          },
          traceContext: Telemetry.captureContext(),
        })
      );
      operation.afterPaint();
    } catch (error) {
      operation.finish('error');
      throw error;
    }
  };

  const change = async (
    request: () => Promise<unknown>,
    copy: { done: string; failed: string }
  ) => {
    otherWriteRevision += 1;
    try {
      await request();
    } catch (error) {
      toast.failure(pullRequestFailureMessage(error, copy.failed));
      return;
    }
    toast.success(copy.done);
    refresh();
  };
  const runChange = (
    request: () => Promise<unknown>,
    copy: { done: string; failed: string }
  ) => fireAndForget(change(request, copy), 'pr-actions');

  const all = (): PrAction[] => {
    const data = detail();
    if (!data) return [];
    const { prRef, pullRequest } = data;
    const target = {
      owner: prRef.owner,
      repo: prRef.repo,
      number: prRef.number,
    };
    const name = prDisplayName(prRef);
    const actions: PrAction[] = [];

    if (pullRequest.status === 'closed') {
      actions.push({
        key: 'reopen',
        label: t('entityActions.prReopen'),
        icon: ArrowCounterClockwise,
        run: () =>
          runChange(() => setState.mutateAsync({ ...target, state: 'open' }), {
            done: t('entityActions.toastPrReopened', { name }),
            failed: t('entityActions.toastPrReopenFailed'),
          }),
      });
    }
    if (pullRequest.status !== 'open') return actions;

    if (pullRequest.draft === true) {
      actions.push({
        key: 'ready-for-review',
        label: t('entityActions.prReadyForReview'),
        icon: Eye,
        run: () =>
          runChange(() => setDraft.mutateAsync({ ...target, draft: false }), {
            done: t('entityActions.toastPrReadyForReview', { name }),
            failed: t('entityActions.toastPrReadyForReviewFailed'),
          }),
      });
    } else {
      let disabledReason: string | undefined;
      if (mergeability() === 'conflicting') {
        disabledReason = t('entityActions.prMergeConflictsTooltip');
      } else if (
        !pullRequestReadyToMerge({
          status: pullRequest.status,
          draft: pullRequest.draft,
          checks: pullRequest.checks,
        })
      ) {
        disabledReason = t('entityActions.prMergeWaitsOnChecksTooltip');
      }
      actions.push({
        key: 'merge',
        label: t('entityActions.prMerge'),
        icon: GitMerge,
        run: () => fireAndForget(mergeCurrent(), 'pr-merge'),
        disabledReason,
      });
    }
    // Draft state unknown: offer neither direction rather than guess.
    if (pullRequest.draft === false) {
      actions.push({
        key: 'convert-to-draft',
        label: t('entityActions.prConvertToDraft'),
        icon: FileDashed,
        run: () =>
          runChange(() => setDraft.mutateAsync({ ...target, draft: true }), {
            done: t('entityActions.toastPrConvertedToDraft', { name }),
            failed: t('entityActions.toastPrConvertToDraftFailed'),
          }),
      });
    }
    actions.push({
      key: 'close',
      label: t('entityActions.prClose'),
      icon: XCircle,
      run: () =>
        runChange(() => setState.mutateAsync({ ...target, state: 'closed' }), {
          done: t('entityActions.toastPrClosed', { name }),
          failed: t('entityActions.toastPrCloseFailed'),
        }),
    });
    return actions;
  };

  const primary = () =>
    all().find(
      (action) => action.key === 'merge' || action.key === 'ready-for-review'
    );

  return {
    all,
    primary,
    secondary: () => {
      const primaryKey = primary()?.key;
      return all().filter((action) => action.key !== primaryKey);
    },
    pending,
    mergeWithMethod: (method) => mergeCurrent(method),
    mergeResult: () => {
      const target = merge.target();
      const response = merge.result();
      return target && response ? { target, response } : undefined;
    },
    mergeWhenReadyResult: () => {
      const request = autoMerge.variables?.request;
      const response = autoMerge.data;
      if (!request || !response) return undefined;
      return {
        request,
        response: { ...response, mergeRequest: queueResult() },
      };
    },
    retryMergeStatus: () =>
      queueResult()?.status === 'pending'
        ? queueStatus.refetch()
        : merge.retryStatus(),
    setMergeWhenReady,
  };
}

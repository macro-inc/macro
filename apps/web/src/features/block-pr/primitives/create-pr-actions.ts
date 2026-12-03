import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import Eye from '@icon/system/regular/eye.svg';
import FileDashed from '@icon/system/regular/file-dashed.svg';
import GitMerge from '@icon/system/regular/git-merge.svg';
import XCircle from '@icon/system/regular/x-circle.svg';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { queryClient } from '@queries/client';
import { invalidateActivePrGithubQueries } from '@queries/storage/pr-detail-sync';
import { useSetGithubPullRequestDraftMutation } from '@queries/storage/pr-draft';
import { useSetGithubPullRequestStateMutation } from '@queries/storage/pr-state';
import type { GithubPullRequestMergeability } from '@service-auth/generated/schemas';
import {
  type Accessor,
  type Component,
  getOwner,
  type JSX,
  type Owner,
} from 'solid-js';
import type { PrForeignEntityData } from '../data/queries';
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
  const refresh = (id?: string) => {
    const account = currentQueryAccount();
    if (id && account)
      fireAndForget(
        invalidateActivePrGithubQueries(queryClient, id, () =>
          isCurrentQueryAccount(account)
        ),
        'pr-live-refresh'
      );
  };
  const merge = createMergePullRequestAction({
    confirm: (target) => confirmMerge(target, owner),
    onMerged: (target) => refresh(target.foreignEntityId),
    canMerge: (target) => {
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
  const setDraft = useSetGithubPullRequestDraftMutation();
  const setState = useSetGithubPullRequestStateMutation();

  const change = async (
    foreignEntityId: string,
    request: () => Promise<unknown>,
    copy: { done: string; failed: string }
  ) => {
    const account = currentQueryAccount();
    if (!account) return;
    try {
      await request();
    } catch (error) {
      if (!isCurrentQueryAccount(account)) return;
      toast.failure(pullRequestFailureMessage(error, copy.failed));
      return;
    }
    if (!isCurrentQueryAccount(account)) return;
    toast.success(copy.done);
    refresh(foreignEntityId);
  };
  const runChange = (
    foreignEntityId: string,
    request: () => Promise<unknown>,
    copy: { done: string; failed: string }
  ) => fireAndForget(change(foreignEntityId, request, copy), 'pr-actions');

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
          runChange(
            data.id,
            () => setState.mutateAsync({ ...target, state: 'open' }),
            {
              done: t('entityActions.toastPrReopened', { name }),
              failed: t('entityActions.toastPrReopenFailed'),
            }
          ),
      });
    }
    if (pullRequest.status !== 'open') return actions;

    if (pullRequest.draft === true) {
      actions.push({
        key: 'ready-for-review',
        label: t('entityActions.prReadyForReview'),
        icon: Eye,
        run: () =>
          runChange(
            data.id,
            () => setDraft.mutateAsync({ ...target, draft: false }),
            {
              done: t('entityActions.toastPrReadyForReview', { name }),
              failed: t('entityActions.toastPrReadyForReviewFailed'),
            }
          ),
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
        run: () => {
          const mergeTarget = {
            ...prRef,
            title: pullRequest.name,
            foreignEntityId: data.id,
          };
          fireAndForget(merge.merge(mergeTarget), 'pr-merge');
        },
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
          runChange(
            data.id,
            () => setDraft.mutateAsync({ ...target, draft: true }),
            {
              done: t('entityActions.toastPrConvertedToDraft', { name }),
              failed: t('entityActions.toastPrConvertToDraftFailed'),
            }
          ),
      });
    }
    actions.push({
      key: 'close',
      label: t('entityActions.prClose'),
      icon: XCircle,
      run: () =>
        runChange(
          data.id,
          () => setState.mutateAsync({ ...target, state: 'closed' }),
          {
            done: t('entityActions.toastPrClosed', { name }),
            failed: t('entityActions.toastPrCloseFailed'),
          }
        ),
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
    pending: () => merge.pending() || setDraft.isPending || setState.isPending,
  };
}

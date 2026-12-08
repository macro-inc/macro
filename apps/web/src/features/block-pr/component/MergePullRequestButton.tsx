import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import GitMerge from '@icon/system/regular/git-merge.svg';
import type { GithubPullRequestMergeability } from '@service-auth/generated/schemas';
import { Button, ButtonGroup, type ButtonSize, cn, confirmDialog } from '@ui';
import { getOwner, type Owner, Show } from 'solid-js';
import {
  createMergePullRequestAction,
  type MergePullRequestTarget,
} from '../primitives/create-merge-pull-request-action';
import {
  type PullRequestCheck,
  pullRequestReadyToMerge,
} from '../primitives/pull-request-ready-to-merge';
import { prDisplayName } from '../util/prKey';

/** Ask before merging, naming the pull request. */
export function confirmMergePullRequest(
  target: MergePullRequestTarget,
  owner: Owner | null
) {
  return confirmDialog(
    {
      title: t('entityActions.prMergeConfirmTitle'),
      get body() {
        return (
          <div class="space-y-4 pt-2">
            <div class="flex items-start gap-3 rounded-lg border border-edge-muted bg-input p-3">
              <GitMerge
                aria-hidden="true"
                class="mt-0.5 size-4 shrink-0 text-ink-muted"
              />
              <div class="min-w-0 space-y-1">
                <Show when={target.title}>
                  <p class="text-sm font-medium text-ink wrap-anywhere">
                    {target.title}
                  </p>
                </Show>
                <p class="text-xs text-ink-muted wrap-anywhere">
                  {prDisplayName(target)}
                </p>
              </div>
            </div>
            <p>
              {target.includeStack
                ? t('entityActions.prMergeStackDescription')
                : t('entityActions.prMergeDescription')}
            </p>
          </div>
        );
      },
      confirmLabel: t('entityActions.prMergeConfirmLabel'),
    },
    { owner }
  );
}

/** Native automatic-merge changes require consent for the covering stack scope. */
export function confirmAutoMergeStackChange(
  enabled: boolean,
  owner: Owner | null
) {
  return confirmDialog(
    {
      title: t('prPage.autoMergeStackConfirm'),
      body: enabled
        ? t('prPage.autoMergeStackEnable')
        : t('prPage.autoMergeStackDisable'),
      confirmLabel: t('prPage.autoMergeStackConfirmLabel'),
      class: 'w-120',
      bodyClass: 'p-6',
      footerClass: 'border-t-0 px-6 pb-6 pt-0',
    },
    { owner }
  );
}

/**
 * Merge an eligible open PR, or retry the read for an already accepted merge.
 * Recovery stays available when eligibility changes; it never submits a write.
 * GitHub's own permissions decide whether a new merge goes through.
 */
export function MergePullRequestButton(props: {
  target: MergePullRequestTarget;
  status: string | null | undefined;
  draft?: boolean | null;
  checks?: readonly PullRequestCheck[] | null;
  mergeability?: GithubPullRequestMergeability | null;
  size?: ButtonSize;
  class?: string;
  /** Hide the label and show the icon alone, with the label as its name. */
  iconOnly?: boolean;
  grouped?: boolean;
  onMerged?: () => void;
}) {
  const owner = getOwner();
  const ownsTarget = (target: MergePullRequestTarget) =>
    target.owner === props.target.owner &&
    target.repo === props.target.repo &&
    target.number === props.target.number &&
    target.foreignEntityId === props.target.foreignEntityId;
  const action = createMergePullRequestAction({
    target: () => props.target,
    onMerged: (target) => {
      if (ownsTarget(target)) props.onMerged?.();
    },
    confirm: (target) => confirmMergePullRequest(target, owner),
    canMerge: (target) =>
      ownsTarget(target) &&
      pullRequestReadyToMerge({
        status: props.status,
        draft: props.draft,
        checks: props.checks,
        mergeability: props.mergeability,
      }),
  });
  const retry = () => action.statusError();
  const label = () =>
    retry()
      ? t('entityActions.prMergeRetryStatus')
      : action.pending()
        ? t('entityActions.prMerging')
        : t('entityActions.prMerge');
  const Control = props.grouped ? ButtonGroup.Button : Button;
  return (
    <Show
      when={
        retry() ||
        pullRequestReadyToMerge({
          status: props.status,
          draft: props.draft,
          checks: props.checks,
        })
      }
    >
      <Control
        variant={retry() ? 'secondary' : 'success'}
        size={props.size ?? 'sm'}
        class={cn('shrink-0', props.class)}
        aria-label={t(
          retry()
            ? 'entityActions.prMergeRetryStatusAria'
            : action.pending()
              ? 'entityActions.prMergingAria'
              : 'entityActions.prMergeAria',
          { identifier: props.target.number.toString() }
        )}
        disabled={
          retry()
            ? action.statusFetching()
            : action.pending() ||
              !pullRequestReadyToMerge({
                status: props.status,
                draft: props.draft,
                checks: props.checks,
                mergeability: props.mergeability,
              })
        }
        tooltip={
          retry()
            ? t('entityActions.prMergeStatusUnknownTooltip')
            : props.mergeability === 'conflicting'
              ? t('entityActions.prMergeConflictsTooltip')
              : undefined
        }
        aria-description={
          retry()
            ? t('entityActions.prMergeStatusUnknownTooltip')
            : props.mergeability === 'conflicting'
              ? t('entityActions.prMergeConflictsTooltip')
              : undefined
        }
        data-merge-pull-request={props.target.number}
        on:click={(event) => {
          event.stopPropagation();
          if (retry())
            fireAndForget(action.retryStatus(), 'pr-merge-status-retry');
          else fireAndForget(action.merge(props.target), 'pr-merge');
        }}
      >
        <GitMerge aria-hidden="true" class="size-3.5" />
        <Show when={!props.iconOnly}>
          <span>{label()}</span>
        </Show>
      </Control>
    </Show>
  );
}

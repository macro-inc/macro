import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { getAllowedHttpUrl } from '@core/util/url';
import {
  CheckStateIcon,
  checkDurationText,
} from '@entity/composed/list-entity/foreign';
import WarningCircle from '@icon/system/fill/warning-circle-fill.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import GitMerge from '@icon/system/regular/git-merge.svg';
import { Button, type ButtonSize, Card, cn, Item, ToggleSwitch } from '@ui';
import { createMemo, For, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { PrStatusIcon } from '../../component/PrStatus';
import { usePrPage } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { PrChecksDialog } from '../../pr-checks-dialog';
import { prMergeState, prPageReviewers } from '../../primitives/pr-merge-state';
import { prPageReadyToMerge } from '../../primitives/pr-page-state';
import { PrCheckRunRow } from './pr-check-run-row';
import { PrGithubAvatar } from './pr-header';

type MergeState = ReturnType<typeof prMergeState>;

function PrMergeHeading(props: { page: PrPageReadModel; state: MergeState }) {
  const reviewerVariant = () => props.state.viewerReviewer;
  const heading = () => {
    const kind = props.state.blocker;
    const author = props.page.pullRequest.authorLogin;
    if (kind === 'draft')
      return reviewerVariant() && author
        ? t('prPage.waitingOn', { name: author })
        : t('prPage.draft');
    if (kind === 'conflicts') {
      if (reviewerVariant() && author)
        return t('prPage.waitingOn', { name: author });
      return props.page.baseBranch
        ? t('prPage.conflictsWith', { branch: props.page.baseBranch })
        : t('prPage.conflicts');
    }
    if (kind === 'checks-failed')
      return t('prPage.failedCheckCount', {
        count: props.state.checks.failed.length,
      });
    if (kind === 'changes-requested') {
      if (props.state.viewerRequestedChanges && author)
        return t('prPage.waitingOn', { name: author });
      const login = props.state.requester?.login;
      return login
        ? t('prPage.requestedChangesBy', { name: login })
        : t('prPage.changesRequested');
    }
    if (kind === 'review-requested') {
      if (props.state.viewerRequested) return t('prPage.yourReviewRequested');
      const login = props.state.requested[0]?.login;
      return login
        ? t('prPage.waitingOn', { name: login })
        : t('prPage.waitingOnReview');
    }
    if (kind === 'checks-running') return t('prPage.waitingOnChecks');
    return t('prPage.readyToMerge');
  };
  return <>{heading()}</>;
}

function PrMergeIcon(props: { page: PrPageReadModel; state: MergeState }) {
  const avatar = () => {
    if (props.state.blocker === 'review-requested')
      return props.state.viewerRequested
        ? props.state.viewer?.login
        : props.state.requested[0]?.login;
    if (props.state.blocker === 'changes-requested')
      return props.state.viewerRequestedChanges
        ? props.page.pullRequest.authorLogin
        : props.state.requester?.login;
    if (
      (props.state.blocker === 'conflicts' ||
        props.state.blocker === 'draft') &&
      props.state.viewerReviewer
    )
      return props.page.pullRequest.authorLogin;
    return undefined;
  };
  return (
    <Show
      when={avatar()}
      fallback={
        <Switch fallback={<CheckStateIcon state="success" circle />}>
          <Match when={props.state.blocker === 'draft'}>
            <PrStatusIcon status="draft" class="size-5" />
          </Match>
          <Match when={props.state.blocker === 'conflicts'}>
            <WarningCircle class="size-5 text-failure-ink" />
          </Match>
          <Match
            when={
              props.state.blocker === 'checks-failed' ||
              props.state.blocker === 'changes-requested'
            }
          >
            <CheckStateIcon state="failure" circle />
          </Match>
          <Match when={props.state.blocker === 'checks-running'}>
            <CheckStateIcon state="running" circle />
          </Match>
          <Match when={props.state.blocker === 'review-requested'}>
            <CheckStateIcon state="pending" />
          </Match>
        </Switch>
      }
    >
      {(login) => <PrGithubAvatar login={login()} size="md" />}
    </Show>
  );
}

export function PrMergeBox(props: { page: PrPageReadModel; phone?: boolean }) {
  const { actions } = usePrPage();
  const { layout } = useChanges();
  const flow = useFlow();
  const [dialog, setDialog] = createStore<{
    open: boolean;
    trigger?: HTMLButtonElement;
  }>({ open: false });
  const state = createMemo(() => prMergeState(props.page));
  const reviewerVariant = () => state().viewerReviewer;
  const checks = () => props.page.pullRequest.checks ?? [];
  const allChecksPassed = () =>
    checks().length > 0 &&
    state().checks.failed.length === 0 &&
    state().checks.pending.length === 0;
  const visibleChecks = () =>
    [
      ...state().checks.failed,
      ...state().checks.pending,
      ...state().checks.passed,
      ...state().checks.other,
    ].slice(0, 4);
  const subline = () => {
    const kind = state().blocker;
    if (kind === 'draft')
      return reviewerVariant()
        ? t('prPage.draft')
        : t('prPage.notReadyForReview');
    if (kind === 'conflicts') {
      const paths = props.page.conflictingFiles;
      if (!paths) return undefined;
      if (reviewerVariant())
        return props.page.baseBranch
          ? t('prPage.conflictsInFiles', {
              branch: props.page.baseBranch,
              count: paths.length,
            })
          : undefined;
      return t('prPage.fileCount', { count: paths.length });
    }
    if (kind === 'checks-failed') {
      const failed = state().checks.failed[0];
      const duration = failed && checkDurationText(failed, Date.now());
      return failed && duration
        ? t('prPage.checkFailedAfter', { name: failed.name, duration })
        : undefined;
    }
    if (kind === 'changes-requested') {
      if (state().viewerRequestedChanges)
        return t('prPage.youRequestedChanges');
      const count = state().reviewComments;
      return count !== undefined
        ? t('prPage.reviewCommentCount', { count })
        : undefined;
    }
    if (kind === 'review-requested')
      return props.page.requiredApprovals !== undefined
        ? t('prPage.approvalProgress', {
            count: state().approved,
            total: props.page.requiredApprovals,
          })
        : undefined;
    if (kind === 'checks-running')
      return t('prPage.runningAndPassed', {
        count: state().checks.pending.length,
        passed: state().checks.passed.length,
      });
    return props.page.baseBranch
      ? t('prPage.intoBranch', { branch: props.page.baseBranch })
      : undefined;
  };
  const conflictStatus = () => {
    if (props.page.mergeState !== 'mergeable')
      return t('prPage.checkingForConflicts');
    return props.page.baseBranch
      ? t('prPage.noConflicts', { branch: props.page.baseBranch })
      : t('prPage.noConflictsShort');
  };
  const externalAction = () => {
    if (state().blocker === 'checks-failed') {
      const url = getAllowedHttpUrl(state().checks.failed[0]?.url);
      if (url) return { label: t('prPage.viewLogs'), url };
    }
    if (state().blocker === 'conflicts' && !reviewerVariant()) {
      const url = getAllowedHttpUrl(props.page.pullRequest.url);
      if (url) return { label: t('prPage.resolveOnGithub'), url };
    }
    if (
      state().blocker === 'changes-requested' &&
      !state().viewerRequestedChanges
    ) {
      const url = getAllowedHttpUrl(state().review?.url);
      if (url) return { label: t('prPage.viewReview'), url };
    }
    return undefined;
  };
  const readyAction = () =>
    state().blocker === 'draft' &&
    !reviewerVariant() &&
    !!actions.changeState.run &&
    actions.changeState.availableFor('ready-for-review');
  const reviewAction = () =>
    state().blocker === 'review-requested' && state().viewerRequested;

  return (
    <Show when={props.page.pullRequest.status === 'open'}>
      <Card
        variant="raised"
        offset={2}
        class={cn(
          'overflow-hidden bg-surface not-touch:shadow-(--elevation-ambient-shadow)! after:hidden touch:border-0',
          props.phone &&
            'rounded-none pb-[var(--mobile-content-inset-bottom,var(--safe-bottom,0px))]'
        )}
      >
        <Card.Header
          class="flex-row items-center gap-3 text-sm leading-5"
          classList={{ 'py-5': props.phone }}
        >
          <span
            class="flex h-lh w-6 shrink-0 self-start items-center justify-center"
            aria-hidden="true"
          >
            <PrMergeIcon page={props.page} state={state()} />
          </span>
          <Item.Content class="self-start">
            <Card.Title>
              <PrMergeHeading page={props.page} state={state()} />
            </Card.Title>
            <Show when={subline()}>
              {(text) => <Card.Description>{text()}</Card.Description>}
            </Show>
          </Item.Content>
          <Show when={reviewAction()}>
            <Button size="sm" variant="secondary" onClick={layout.open}>
              {t('prPage.reviewChanges')}
            </Button>
          </Show>
          <Show when={readyAction()}>
            <Button
              size="sm"
              variant="secondary"
              disabled={actions.pending()}
              loading={actions.pending()}
              onClick={() => {
                if (!readyAction() || actions.pending()) return;
                fireAndForget(
                  flow.task('pr.ready-for-review', async () => {
                    await actions.changeState.run?.('ready-for-review');
                  }),
                  'pr-ready-for-review'
                );
              }}
            >
              {t('prPage.readyForReview')}
            </Button>
          </Show>
          <Show when={externalAction()}>
            {(action) => (
              <Button
                as="a"
                href={action().url}
                target="_blank"
                rel="noreferrer"
                size="sm"
                variant="secondary"
              >
                {action().label}
                <ArrowSquareOut class="size-3" />
              </Button>
            )}
          </Show>
        </Card.Header>
        <Show
          when={
            props.page.mergeState === 'conflicting' &&
            props.page.conflictingFiles?.length
          }
        >
          <Card.Body>
            <For each={props.page.conflictingFiles}>
              {(path) => (
                <div class="flex min-h-7 items-center gap-2">
                  <WarningCircle class="size-4 shrink-0 text-failure-ink" />
                  <span
                    class="min-w-0 truncate font-mono text-xs text-ink-muted"
                    title={path}
                  >
                    {path}
                  </span>
                </div>
              )}
            </For>
          </Card.Body>
        </Show>
        <Show when={props.page.mergeState !== 'conflicting'}>
          <div class="px-4">
            <div class="flex min-h-8 touch:min-h-11 items-center gap-2">
              <Show
                when={props.page.mergeState === 'mergeable'}
                fallback={
                  <CheckStateIcon state="pending" animated={false} size="md" />
                }
              >
                <CheckStateIcon state="success" circle size="md" />
              </Show>
              <span class="min-w-0 truncate text-sm text-ink-muted">
                {conflictStatus()}
              </span>
            </div>
          </div>
        </Show>
        <Show when={checks().length}>
          <div class="p-1.5">
            <div class="rounded-md bg-inset">
              <Card.Body>
                <Show when={!allChecksPassed()}>
                  <For each={visibleChecks()}>
                    {(check) => (
                      <PrCheckRunRow
                        check={check}
                        density="merge"
                        class="-mx-2"
                      />
                    )}
                  </For>
                </Show>
                {/* Offset the shared Button's 8px padding and 1px border to align icon/name columns. */}
                <div class="relative -mx-[9px] h-8 touch:h-11">
                  <Button
                    size="md"
                    variant="ghost"
                    fullWidth
                    aria-haspopup="dialog"
                    class="absolute inset-0 justify-start"
                    onClick={(event) =>
                      setDialog({ open: true, trigger: event.currentTarget })
                    }
                  >
                    <Show
                      when={allChecksPassed()}
                      fallback={<CaretRight class="size-4 shrink-0" />}
                    >
                      <CheckStateIcon state="success" circle size="md" />
                    </Show>
                    <span class="min-w-0 truncate">
                      {allChecksPassed()
                        ? t('prPage.allChecksPassed')
                        : t('prPage.viewAllChecks')}
                    </span>
                  </Button>
                </div>
              </Card.Body>
            </div>
          </div>
        </Show>
        <Card.Footer
          class="justify-end border-0"
          classList={{ 'py-5': props.phone }}
        >
          <Show when={actions.mergeWhenReady.available()}>
            <ToggleSwitch
              size="sm"
              class="mr-auto"
              label={t('prPage.mergeWhenReady')}
              checked={props.page.mergeWhenReady ?? false}
              disabled={actions.pending()}
              onChange={(enabled) => {
                if (actions.pending() || !actions.mergeWhenReady.available())
                  return;
                fireAndForget(
                  flow.task('pr.merge-when-ready', async () => {
                    await actions.mergeWhenReady.run?.(enabled);
                  }),
                  'pr-merge-when-ready'
                );
              }}
            />
          </Show>
          <PrMergeButton page={props.page} />
        </Card.Footer>
      </Card>
      <PrChecksDialog
        page={props.page}
        open={dialog.open}
        onOpenChange={(open) => setDialog('open', open)}
        returnFocus={dialog.trigger}
      />
    </Show>
  );
}

export function PrMergeButton(props: {
  page: PrPageReadModel;
  size?: ButtonSize;
  fullWidth?: boolean;
  onAction?: () => void;
}) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const retry = () => actions.changeState.availableFor('retry-merge-status');
  const label = () =>
    retry() ? t('entityActions.prMergeRetryStatus') : t('prPage.merge');
  const enabled = () =>
    retry() ||
    (prPageReadyToMerge({
      ...props.page.pullRequest,
      mergeState: props.page.mergeState,
      reviewers: prPageReviewers(props.page),
      requiredApprovals: props.page.requiredApprovals,
    }) &&
      actions.changeState.availableFor('merge') &&
      !actions.pending());
  return (
    <Button
      size={props.size ?? 'sm'}
      variant={enabled() ? 'success' : 'secondary'}
      loading={!retry() && actions.pending()}
      disabled={!enabled()}
      fullWidth={props.fullWidth}
      aria-label={label()}
      onClick={() => {
        if (!enabled()) return;
        props.onAction?.();
        fireAndForget(
          flow.task('pr.merge', async () => {
            await actions.changeState.run?.(
              retry() ? 'retry-merge-status' : 'merge'
            );
          }),
          'pr-merge'
        );
      }}
    >
      <GitMerge class="size-3.5 touch:size-5" />
      {label()}
    </Button>
  );
}

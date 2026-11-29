import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  CheckStateIcon,
  checkDurationText,
} from '@entity/composed/list-entity/foreign';
import WarningCircle from '@icon/system/fill/warning-circle-fill.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import GitMerge from '@icon/system/regular/git-merge.svg';
import { Badge, Button, Card, Item, Layer } from '@ui';
import { createMemo, For, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { PrStatusIcon } from '../../component/PrStatus';
import { usePrPage } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { checkOutcome } from '../../data/checks';
import { PrChecksDialog } from '../../pr-checks-dialog';
import { prMergeState, prPageReviewers } from '../../primitives/pr-merge-state';
import { prPageReadyToMerge } from '../../primitives/pr-page-state';
import { PrGithubAvatar } from './pr-header';

export function PrMergeBox(props: { page: PrPageReadModel }) {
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
  const avatar = () => {
    if (state().blocker === 'review-requested')
      return state().viewerRequested
        ? state().viewer?.login
        : state().requested[0]?.login;
    if (state().blocker === 'changes-requested')
      return state().viewerRequestedChanges
        ? props.page.pullRequest.authorLogin
        : state().requester?.login;
    if (
      (state().blocker === 'conflicts' || state().blocker === 'draft') &&
      reviewerVariant()
    )
      return props.page.pullRequest.authorLogin;
    return undefined;
  };
  const heading = () => {
    const kind = state().blocker;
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
        count: state().checks.failed.length,
      });
    if (kind === 'changes-requested') {
      if (state().viewerRequestedChanges && author)
        return t('prPage.waitingOn', { name: author });
      const login = state().requester?.login;
      return login
        ? t('prPage.requestedChangesBy', { name: login })
        : t('prPage.changesRequested');
    }
    if (kind === 'review-requested') {
      if (state().viewerRequested) return t('prPage.yourReviewRequested');
      const login = state().requested[0]?.login;
      return login
        ? t('prPage.waitingOn', { name: login })
        : t('prPage.waitingOnReview');
    }
    if (kind === 'checks-running') return t('prPage.waitingOnChecks');
    return t('prPage.readyToMerge');
  };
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
  const externalAction = () => {
    if (state().blocker === 'checks-failed') {
      const url = state().checks.failed[0]?.url;
      if (url) return { label: t('prPage.viewLogs'), url };
    }
    if (state().blocker === 'conflicts' && !reviewerVariant()) {
      const url = props.page.pullRequest.url;
      if (url) return { label: t('prPage.resolveOnGithub'), url };
    }
    if (
      state().blocker === 'changes-requested' &&
      !state().viewerRequestedChanges
    ) {
      const url = state().review?.url;
      if (url) return { label: t('prPage.viewReview'), url };
    }
    return undefined;
  };
  const readyAction = () =>
    state().blocker === 'draft' &&
    !reviewerVariant() &&
    actions.changeState.availableFor('ready-for-review');
  const reviewAction = () =>
    state().blocker === 'review-requested' && state().viewerRequested;
  const checksState = () => {
    if (state().checks.failed.length) return 'failure';
    if (state().checks.pending.length) return 'running';
    if (state().checks.passed.length) return 'success';
    return 'skipped';
  };
  const reviewsState = () =>
    state().approved < (props.page.requiredApprovals ?? 0) ||
    state().requested.length > 0
      ? 'pending'
      : 'success';

  return (
    <Show when={props.page.pullRequest.status === 'open'}>
      <Card
        variant="raised"
        class="overflow-hidden not-touch:shadow-(--elevation-ambient-shadow)! after:hidden touch:border-0"
      >
        <Card.Header class="flex-row items-center gap-3 text-sm leading-5">
          <span
            class="flex h-lh w-6 shrink-0 self-start items-center justify-center"
            aria-hidden="true"
          >
            <Show
              when={avatar()}
              fallback={
                <Switch fallback={<CheckStateIcon state="success" circle />}>
                  <Match when={state().blocker === 'draft'}>
                    <PrStatusIcon status="draft" class="size-5" />
                  </Match>
                  <Match when={state().blocker === 'conflicts'}>
                    <WarningCircle class="size-5 text-failure-ink" />
                  </Match>
                  <Match
                    when={
                      state().blocker === 'checks-failed' ||
                      state().blocker === 'changes-requested'
                    }
                  >
                    <CheckStateIcon state="failure" circle />
                  </Match>
                  <Match when={state().blocker === 'checks-running'}>
                    <CheckStateIcon state="running" circle />
                  </Match>
                  <Match when={state().blocker === 'review-requested'}>
                    <CheckStateIcon state="pending" />
                  </Match>
                </Switch>
              }
            >
              {(login) => <PrGithubAvatar login={login()} size="md" />}
            </Show>
          </span>
          <Item.Content class="self-start">
            <Card.Title>{heading()}</Card.Title>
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
              onClick={() =>
                fireAndForget(
                  flow.task('pr.ready-for-review', async () => {
                    await actions.changeState.run?.('ready-for-review');
                  }),
                  'pr-ready-for-review'
                )
              }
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
        <Show when={checks().length}>
          <div class="p-1.5">
            <Layer offset={1}>
              <Card.Body class="rounded-md bg-surface">
                <Switch>
                  <Match when={allChecksPassed()}>
                    <button
                      type="button"
                      data-press-surface
                      aria-haspopup="dialog"
                      class="-mx-2 flex h-8 w-[calc(100%+1rem)] min-w-0 items-center gap-2 rounded-lg px-2 text-left text-sm text-ink-muted not-touch:hover:bg-hover not-touch:active:bg-active focus-visible:bg-hover focus-visible:outline-2 focus-visible:outline-accent touch:h-11"
                      onClick={(event) =>
                        setDialog({ open: true, trigger: event.currentTarget })
                      }
                    >
                      <CheckStateIcon state="success" circle size="md" />
                      <span class="min-w-0 truncate">
                        {t('prPage.allChecksPassed')}
                      </span>
                    </button>
                  </Match>
                  <Match when={!allChecksPassed()}>
                    <For each={visibleChecks()}>
                      {(check) => {
                        const outcome = () => checkOutcome(check);
                        const icon = () =>
                          (
                            ({
                              failed: 'failure',
                              pending: 'running',
                              passed: 'success',
                              other: 'skipped',
                            }) as const
                          )[outcome()];
                        const duration = () =>
                          checkDurationText(check, Date.now());
                        return (
                          <div class="flex h-8 min-w-0 items-center gap-2 touch:h-11">
                            <CheckStateIcon state={icon()} circle size="md" />
                            <span
                              class="min-w-0 flex-1 truncate text-sm text-ink-muted"
                              title={check.name}
                            >
                              {check.name}
                            </span>
                            <Show when={duration()}>
                              {(text) => (
                                <span class="shrink-0 text-xs text-ink-extra-muted tabular-nums">
                                  {text()}
                                </span>
                              )}
                            </Show>
                            <Show when={check.url}>
                              {(url) => (
                                <Button
                                  as="a"
                                  href={url()}
                                  target="_blank"
                                  rel="noreferrer"
                                  size="icon-xs"
                                  variant="ghost"
                                  aria-label={t('prPage.openCheckRun', {
                                    name: check.name,
                                  })}
                                >
                                  <ArrowSquareOut class="size-3" />
                                </Button>
                              )}
                            </Show>
                          </div>
                        );
                      }}
                    </For>
                    {/* Align Button's padded label with the check names, excluding its border. */}
                    <Button
                      size="sm"
                      variant="ghost"
                      class="ml-4 -translate-x-px"
                      onClick={(event) =>
                        setDialog({ open: true, trigger: event.currentTarget })
                      }
                    >
                      {t('prPage.viewAllChecks')}
                    </Button>
                  </Match>
                </Switch>
              </Card.Body>
            </Layer>
          </div>
        </Show>
        <Card.Footer class="border-0">
          <div class="flex min-w-0 flex-1 flex-wrap items-center gap-2">
            <Show
              when={
                state().requester || props.page.requiredApprovals !== undefined
              }
            >
              <Badge variant="secondary" size="sm">
                <Show
                  when={state().requester}
                  fallback={
                    <Show
                      when={reviewsState() === 'pending'}
                      fallback={
                        <CheckStateIcon state="success" circle size="xs" />
                      }
                    >
                      <CheckStateIcon state="pending" size="xs" />
                    </Show>
                  }
                >
                  <CheckStateIcon state="failure" circle size="xs" />
                </Show>
                {state().requester
                  ? t('prPage.changesRequested')
                  : t('prPage.reviewsProgress', {
                      count: state().approved,
                      total: props.page.requiredApprovals ?? 0,
                    })}
              </Badge>
            </Show>
            <Show when={checks().length}>
              <Badge variant="secondary" size="sm">
                <CheckStateIcon state={checksState()} circle size="xs" />
                {t('prPage.checkProgress', {
                  count: state().checks.passed.length,
                  total: checks().length,
                })}
              </Badge>
            </Show>
            <Show
              when={
                props.page.mergeState === 'mergeable' ||
                props.page.mergeState === 'conflicting'
              }
            >
              <Badge variant="secondary" size="sm">
                <Show
                  when={props.page.mergeState === 'conflicting'}
                  fallback={<CheckStateIcon state="success" circle size="xs" />}
                >
                  <WarningCircle class="size-3 text-failure-ink" />
                </Show>
                {props.page.mergeState === 'conflicting'
                  ? t('prPage.conflictsShort')
                  : t('prPage.noConflictsShort')}
              </Badge>
            </Show>
          </div>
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

export function PrMergeButton(props: { page: PrPageReadModel }) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const enabled = () =>
    prPageReadyToMerge({
      ...props.page.pullRequest,
      mergeState: props.page.mergeState,
      reviewers: prPageReviewers(props.page),
      requiredApprovals: props.page.requiredApprovals,
    }) &&
    actions.changeState.availableFor('merge') &&
    !actions.pending();
  return (
    <Button
      size="sm"
      variant={enabled() ? 'success' : 'secondary'}
      disabled={!enabled()}
      aria-label={t('prPage.merge')}
      onClick={() =>
        fireAndForget(
          flow.task('pr.merge', async () => {
            await actions.changeState.run?.('merge');
          }),
          'pr-merge'
        )
      }
    >
      <GitMerge class="size-3.5" />
      {t('prPage.merge')}
    </Button>
  );
}

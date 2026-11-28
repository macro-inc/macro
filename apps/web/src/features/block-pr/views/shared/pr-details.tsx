import { DiffCounts, StatusLetter } from '@app/components/diff-view';
import { CollapsibleSection } from '@app/components/view-shell';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { GithubLabelPills } from '@entity/components/GithubLabelPill';
import {
  CheckStateIcon,
  checkDurationText,
} from '@entity/composed/list-entity/foreign';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import ArrowsClockwise from '@icon/system/regular/arrows-clockwise.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import Chat from '@icon/system/regular/chat.svg';
import GitMerge from '@icon/system/regular/git-merge.svg';
import X from '@icon/system/regular/x.svg';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Button, Card, cn, Dialog, ToggleSwitch } from '@ui';
import {
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { Dynamic } from 'solid-js/web';
import { PrPriorityIcon } from '../../component/PrLinks';
import { PrStatusIcon } from '../../component/PrStatus';
import { usePrPage } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { checkOutcome } from '../../data/checks';
import {
  type PrListDensity,
  prChecksFitCount,
  prFileCommentCounts,
  prPageReadyToMerge,
  prVisibleChecks,
} from '../../primitives/pr-page-state';
import { PrGithubAvatar } from './pr-header';

type PrChecksDialogState = { open: boolean; trigger?: HTMLButtonElement };

export function PrListRow(props: {
  as?: 'div' | 'button';
  onClick?: () => void;
  'aria-expanded'?: boolean;
  density?: PrListDensity;
  children: JSX.Element;
  class?: string;
}) {
  return (
    <Dynamic
      component={props.as ?? 'div'}
      type={props.as === 'button' ? 'button' : undefined}
      onClick={props.onClick}
      aria-expanded={props['aria-expanded']}
      class={cn(
        'flex min-w-0 items-center gap-2 text-sm',
        props.density === 'touch' ? 'min-h-11' : 'min-h-[30px]',
        props.class
      )}
    >
      {props.children}
    </Dynamic>
  );
}

export function PrDetailsSection(props: {
  title: string;
  count?: number | string;
  children: JSX.Element;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  sectionRef?: (element: HTMLElement) => void;
}) {
  const [localOpen, setLocalOpen] = createSignal(true);
  const open = () => props.open ?? localOpen();
  const setOpen = (next: boolean) => {
    if (props.open === undefined) setLocalOpen(next);
    props.onOpenChange?.(next);
  };
  return (
    <CollapsibleSection.Root
      ref={(element: HTMLDivElement) => props.sectionRef?.(element)}
      open={open()}
      onOpenChange={setOpen}
      class="group flex min-w-0 flex-col gap-2 py-3"
    >
      <CollapsibleSection.Header class="min-h-[30px] touch:min-h-11">
        <CollapsibleSection.Trigger class="min-h-[30px] flex-1 gap-2 px-0 py-0 text-sm font-normal touch:min-h-11">
          <span class="min-w-0 truncate">{props.title}</span>
          <CollapsibleSection.Indicator class="opacity-100" />
          <span class="flex-1" />
          <span class="text-xs">{props.count}</span>
        </CollapsibleSection.Trigger>
      </CollapsibleSection.Header>
      <CollapsibleSection.Content class="pt-0">
        {props.children}
      </CollapsibleSection.Content>
    </CollapsibleSection.Root>
  );
}

export function PrChecksList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
  spacious?: boolean;
  fitContainer?: HTMLDivElement;
}) {
  const { actions } = usePrPage();
  const [expanded, setExpanded] = createSignal(false);
  const [dialog, setDialog] = createStore<PrChecksDialogState>({ open: false });
  const checks = () => props.page.pullRequest.checks ?? [];
  const [list, setList] = createSignal<HTMLDivElement>();
  const [fitLimit, setFitLimit] = createSignal(5);
  const limit = () => (props.fitContainer ? fitLimit() : 5);
  const visible = createMemo(() =>
    prVisibleChecks(checks(), expanded(), limit())
  );
  const canExpand = () => checks().length > limit();
  createResizeObserver(
    () =>
      props.fitContainer
        ? [props.fitContainer, list()].filter(
            (element): element is HTMLDivElement => element != null
          )
        : [],
    () => {
      const viewport = props.fitContainer;
      const root = list();
      const row = root?.firstElementChild;
      if (!viewport || !root || !row) return;
      const rowHeight = row.getBoundingClientRect().height;
      if (rowHeight <= 0) return;
      const gap = Number.parseFloat(getComputedStyle(root).rowGap) || 0;
      setFitLimit(
        prChecksFitCount(checks().length, viewport.clientHeight, rowHeight, gap)
      );
    }
  );
  return (
    <div ref={setList} class={cn('flex flex-col', props.spacious && 'gap-2')}>
      <For
        each={visible()}
        fallback={
          <Show when={checks().length === 0}>
            <PrListRow density={props.density}>
              <span class="text-ink-muted">{t('prPage.noChecks')}</span>
            </PrListRow>
          </Show>
        }
      >
        {(check) => {
          const state = () => {
            const outcome = checkOutcome(check);
            if (outcome === 'failed') return 'failure';
            if (outcome === 'passed') return 'success';
            if (outcome === 'pending') return 'pending';
            return 'skipped';
          };
          return (
            <PrListRow
              density={props.density}
              class={cn(
                'rounded-md px-2 not-touch:hover:bg-hover has-focus-visible:bg-hover focus-visible:bg-hover',
                props.spacious && 'min-h-9 gap-3 px-3 touch:min-h-11'
              )}
            >
              <CheckStateIcon state={state()} circle size="md" />
              <span class="min-w-0 flex-1 truncate">{check.name}</span>
              <span class="text-xs text-ink-muted">
                {checkDurationText(check, Date.now())}
              </span>
              <Show when={check.url}>
                {(url) => (
                  <a
                    href={url()}
                    target="_blank"
                    rel="noreferrer"
                    aria-label={check.name}
                    class="inline-flex size-6 shrink-0 items-center justify-center touch:size-11"
                  >
                    <ArrowSquareOut class="size-3.5 text-ink-muted" />
                  </a>
                )}
              </Show>
              <Show when={actions.rerunChecks.available()}>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t('prPage.refresh')}
                  onClick={() =>
                    fireAndForget(
                      Promise.resolve(actions.rerunChecks.run?.(check.id)),
                      'pr-rerun-check'
                    )
                  }
                >
                  <ArrowsClockwise class="size-4" />
                </Button>
              </Show>
            </PrListRow>
          );
        }}
      </For>
      <Show when={props.fitContainer ? canExpand() : checks().length > 0}>
        <PrListRow
          as="button"
          density={props.density}
          class={cn(
            'justify-start rounded-md px-2 text-ink-muted not-touch:hover:bg-hover focus-visible:bg-hover focus-visible:outline-2 focus-visible:outline-accent',
            props.spacious && 'min-h-9 px-3 touch:min-h-11'
          )}
          aria-expanded={props.fitContainer ? expanded() : undefined}
          onClick={() => {
            if (props.fitContainer) setExpanded(!expanded());
            else {
              const trigger = list()?.lastElementChild;
              setDialog({
                open: true,
                trigger:
                  trigger instanceof HTMLButtonElement ? trigger : undefined,
              });
            }
          }}
        >
          <Show when={props.fitContainer}>
            <CaretDown class={cn('size-3.5', expanded() && 'rotate-180')} />
          </Show>
          {props.fitContainer
            ? expanded()
              ? t('prPage.showLess')
              : t('prPage.showMore')
            : t('prPage.viewAllChecks')}
        </PrListRow>
      </Show>
      <Show when={!props.fitContainer && dialog.open}>
        <PrChecksDialog
          page={props.page}
          open={dialog.open}
          onOpenChange={(open) => setDialog('open', open)}
          returnFocus={dialog.trigger}
        />
      </Show>
    </div>
  );
}

export function PrChecksDialog(props: {
  page: PrPageReadModel;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  returnFocus?: HTMLButtonElement;
}) {
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      position="center"
      layout="flex"
      animate
      class="flex h-[80dvh] w-160 max-h-[80dvh] min-h-0 flex-col overflow-hidden rounded-xl"
      onCloseAutoFocus={(event) => {
        if (!props.returnFocus?.isConnected) return;
        event.preventDefault();
        props.returnFocus.focus({ preventScroll: true });
      }}
    >
      <div class="flex min-h-0 flex-1 flex-col gap-6 overflow-hidden p-6">
        <div class="flex shrink-0 items-center justify-between gap-3">
          <Dialog.Title class="text-base font-medium">
            {t('prPage.checks')}
          </Dialog.Title>
          <Dialog.CloseButton
            as={Button}
            size="icon-sm"
            variant="ghost"
            aria-label={t('prPage.close')}
          >
            <X class="size-4" />
          </Dialog.CloseButton>
        </div>
        <div ref={setViewport} class="min-h-0 flex-1 overflow-y-auto">
          <PrChecksList page={props.page} spacious fitContainer={viewport()} />
        </div>
      </div>
    </Dialog>
  );
}

export function PrReviewerList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
}) {
  const reviewers = () =>
    props.page.reviewers ??
    props.page.requestedReviewers?.map((person) => ({
      ...person,
      state: 'requested' as const,
    }));
  return (
    <div class="flex flex-col">
      <For each={reviewers()}>
        {(reviewer) => (
          <PrListRow density={props.density}>
            <Show when={reviewer.login}>
              {(login) => <PrGithubAvatar login={login()} />}
            </Show>
            <span class="min-w-0 flex-1 truncate">
              {reviewer.login ?? reviewer.githubUserId}
            </span>
            <Switch>
              <Match when={reviewer.state === 'approved'}>
                <CheckStateIcon state="success" circle size="md" />
                <span class="text-xs text-ink-muted">
                  {t('prPage.approved')}
                </span>
              </Match>
              <Match when={reviewer.state === 'changes_requested'}>
                <CheckStateIcon state="failure" circle size="md" />
                <span class="text-xs text-ink-muted">
                  {t('prPage.changesRequested')}
                </span>
              </Match>
              <Match when={reviewer.state === 'requested'}>
                <CheckStateIcon state="pending" circle size="md" />
                <span class="text-xs text-ink-muted">
                  {t('prPage.requested')}
                </span>
              </Match>
              <Match when={reviewer.state === 'dismissed'}>
                <span class="text-xs text-ink-muted">
                  {t('prPage.dismissed')}
                </span>
              </Match>
              <Match when={reviewer.state === 'commented'}>
                <span class="text-xs text-ink-muted">
                  {t('prPage.commented')}
                </span>
              </Match>
            </Switch>
          </PrListRow>
        )}
      </For>
    </div>
  );
}

export function PrStackList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
}) {
  return (
    <div class="flex flex-col">
      <For each={props.page.stack?.items}>
        {(item) => (
          <PrListRow
            density={props.density}
            class={
              item.id === props.page.id ? 'rounded-md bg-hover px-2' : undefined
            }
          >
            <PrStatusIcon status={item.status} />
            <Show when={item.number}>
              <span class="text-xs text-ink-muted">#{item.number}</span>
            </Show>
            <span class="min-w-0 flex-1 truncate">{item.title}</span>
          </PrListRow>
        )}
      </For>
    </div>
  );
}

export function PrLabelList(props: { page: PrPageReadModel }) {
  return (
    <GithubLabelPills
      labels={props.page.pullRequest.labels ?? []}
      class="flex-wrap"
    />
  );
}

export function PrFileList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
  onFile: (path: string) => void;
  filter?: (path: string) => boolean;
}) {
  const { model } = useChanges();
  const { actions } = usePrPage();
  const comments = createMemo(() => props.page.comments);
  const counts = createMemo(() => prFileCommentCounts(comments()));
  return (
    <div class="flex flex-col">
      <For
        each={model.files().filter((file) => props.filter?.(file.path) ?? true)}
      >
        {(file) => (
          <PrListRow density={props.density}>
            <StatusLetter kind={file.kind} />
            <button
              type="button"
              class="min-w-0 flex-1 truncate text-left not-touch:hover:underline"
              title={file.path}
              onClick={() => props.onFile(file.path)}
            >
              {file.path.split('/').at(-1)}
            </button>
            <Show when={counts()[file.path]}>
              <span class="inline-flex items-center gap-1 text-xs text-ink-muted">
                <Chat class="size-3" />
                {counts()[file.path]}
              </span>
            </Show>
            <DiffCounts additions={file.additions} deletions={file.deletions} />
            <Show when={actions.markViewed.available()}>
              <input
                type="checkbox"
                aria-label={t('prPage.markViewed')}
                checked={props.page.viewedFiles?.includes(file.path) ?? false}
                onChange={(event) =>
                  fireAndForget(
                    Promise.resolve(
                      actions.markViewed.run?.(
                        file.path,
                        event.currentTarget.checked
                      )
                    ),
                    'pr-mark-viewed'
                  )
                }
              />
            </Show>
          </PrListRow>
        )}
      </For>
    </div>
  );
}

export function PrLinkedWorkList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
  onTask: (id: string, event: MouseEvent) => void;
}) {
  return (
    <div class="flex flex-col">
      <For each={props.page.links?.tasks}>
        {(task) => (
          <PrListRow density={props.density}>
            <PrPriorityIcon priority={task.priority} class="size-4 shrink-0" />
            <button
              type="button"
              class="min-w-0 flex-1 truncate text-left not-touch:hover:underline"
              onClick={(event) => props.onTask(task.id, event)}
            >
              {task.name}
            </button>
          </PrListRow>
        )}
      </For>
    </div>
  );
}

export function PrDetailsColumn(props: {
  page: PrPageReadModel;
  onFile: (path: string) => void;
  onTask: (id: string, event: MouseEvent) => void;
  checksOpen?: boolean;
  onChecksOpenChange?: (open: boolean) => void;
  checksRef?: (element: HTMLElement) => void;
}) {
  const { model } = useChanges();
  return (
    <div class="flex min-w-0 flex-col gap-2 px-4 py-2">
      <PrDetailsSection
        title={t('prPage.checks')}
        count={props.page.pullRequest.checks?.length ?? 0}
        open={props.checksOpen}
        onOpenChange={props.onChecksOpenChange}
        sectionRef={props.checksRef}
      >
        <PrChecksList page={props.page} />
      </PrDetailsSection>
      <Show when={props.page.reviewers || props.page.requestedReviewers}>
        <PrDetailsSection
          title={t('prPage.reviewers')}
          count={
            props.page.reviewers?.length ??
            props.page.requestedReviewers?.length
          }
        >
          <PrReviewerList page={props.page} />
        </PrDetailsSection>
      </Show>
      <Show when={props.page.stack}>
        <PrDetailsSection title={t('prPage.stack')}>
          <PrStackList page={props.page} />
        </PrDetailsSection>
      </Show>
      <Show when={props.page.pullRequest.labels?.length}>
        <PrDetailsSection title={t('prPage.labels')}>
          <PrLabelList page={props.page} />
        </PrDetailsSection>
      </Show>
      <Show when={model.files().length}>
        <PrDetailsSection
          title={t('prPage.files')}
          count={model.files().length}
        >
          <PrFileList page={props.page} onFile={props.onFile} />
        </PrDetailsSection>
      </Show>
      <Show when={props.page.links?.tasks.length}>
        <PrDetailsSection title={t('prPage.linkedWork')}>
          <PrLinkedWorkList page={props.page} onTask={props.onTask} />
        </PrDetailsSection>
      </Show>
    </div>
  );
}

export function PrMergeBox(props: { page: PrPageReadModel }) {
  const { actions } = usePrPage();
  const [checks, setChecks] = createStore<PrChecksDialogState>({ open: false });
  const ready = () =>
    prPageReadyToMerge({
      ...props.page.pullRequest,
      reviewers: props.page.reviewers,
      mergeState: props.page.mergeState,
    }) && actions.changeState.availableFor('merge');
  const waiting = () =>
    props.page.reviewers?.filter((reviewer) => reviewer.state === 'requested');
  const summary = () => {
    if (props.page.checks.failed)
      return t('prPage.failedChecks', { count: props.page.checks.failed });
    if (props.page.checks.pending)
      return t('prPage.runningChecks', { count: props.page.checks.pending });
    if (ready()) return t('prPage.readyToMerge');
    if (props.page.checks.passed)
      return t('prPage.passedChecks', { count: props.page.checks.passed });
    return t('prPage.noChecks');
  };
  const checkState = () => {
    if (props.page.checks.failed) return 'failure';
    if (props.page.checks.pending) return 'pending';
    if (props.page.checks.passed) return 'success';
    return 'none';
  };
  return (
    <Show when={props.page.pullRequest.status === 'open'}>
      <Card variant="raised">
        <Show when={props.page.viewerIsAuthor && waiting()?.length}>
          <Card.Header>
            <span class="text-sm">
              {t('prPage.waitingOn', {
                name:
                  waiting()
                    ?.map((person) => person.login ?? person.githubUserId)
                    .join(', ') ?? '',
              })}
            </span>
          </Card.Header>
        </Show>
        <Card.Body class="flex flex-col gap-3">
          <div class="flex w-full items-center gap-2 text-sm">
            <CheckStateIcon state={checkState()} circle size="md" />
            <span class={ready() ? 'text-success' : undefined}>
              {summary()}
            </span>
            <Show
              when={
                props.page.checks.pending > 0 || props.page.checks.failed > 0
              }
            >
              <span class="text-ink-muted">
                {t('prPage.passedChecks', { count: props.page.checks.passed })}
              </span>
            </Show>
            <span class="flex-1" />
            <Show when={props.page.pullRequest.checks?.length}>
              <Button
                size="sm"
                variant="ghost"
                onClick={(event) => {
                  setChecks({ open: true, trigger: event.currentTarget });
                }}
              >
                {t('prPage.viewAllChecks')}
              </Button>
            </Show>
          </div>
          <Show when={checks.open}>
            <PrChecksDialog
              page={props.page}
              open={checks.open}
              onOpenChange={(open) => setChecks('open', open)}
              returnFocus={checks.trigger}
            />
          </Show>
          <Show
            when={
              props.page.mergeState === 'mergeable' && props.page.baseBranch
            }
          >
            <div class="flex items-center gap-2 text-sm text-ink-muted">
              <CheckStateIcon state="success" size="md" />
              <span>
                {t('prPage.noConflicts', {
                  branch: props.page.baseBranch ?? '',
                })}
              </span>
            </div>
          </Show>
          <Show when={props.page.mergeState === 'conflicting'}>
            <div class="text-sm text-failure">{t('prPage.conflicts')}</div>
          </Show>
        </Card.Body>
        <Card.Footer class="flex items-center justify-between gap-3">
          <Show when={!ready() && actions.mergeWhenReady.available()}>
            <ToggleSwitch
              size="sm"
              label={t('prPage.mergeWhenReady')}
              checked={props.page.mergeWhenReady ?? false}
              onChange={(enabled) =>
                fireAndForget(
                  Promise.resolve(actions.mergeWhenReady.run?.(enabled)),
                  'pr-auto-merge'
                )
              }
            />
          </Show>
          <span class="flex-1" />
          <PrMergeButton page={props.page} />
        </Card.Footer>
      </Card>
    </Show>
  );
}

export function PrMergeButton(props: {
  page: PrPageReadModel;
  compact?: boolean;
  size?: 'xs' | 'sm';
}) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const enabled = () =>
    prPageReadyToMerge({
      ...props.page.pullRequest,
      mergeState: props.page.mergeState,
      reviewers: props.page.reviewers,
    }) &&
    actions.changeState.availableFor('merge') &&
    !actions.pending();
  const size = () => {
    if (props.compact) return props.size === 'xs' ? 'icon-xs' : 'icon-sm';
    return props.size ?? 'sm';
  };
  return (
    <Button
      size={size()}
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
      <GitMerge class="size-4" />
      <Show when={!props.compact}>{t('prPage.merge')}</Show>
    </Button>
  );
}

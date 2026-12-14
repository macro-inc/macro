import { DiffCounts, StatusLetter } from '@app/components/diff-view';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { GithubLabelPills } from '@entity/components/GithubLabelPill';
import ArrowsClockwise from '@icon/system/regular/arrows-clockwise.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import Chat from '@icon/system/regular/chat.svg';
import { getCachedPullRequestByGithubKey } from '@queries/storage/pr-mention';
import { Button, cn } from '@ui';
import { createMemo, createSignal, For, type JSX, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { Dynamic } from 'solid-js/web';
import { PrPriorityIcon } from '../../component/PrLinks';
import { PrStatusIcon } from '../../component/PrStatus';
import { useOpenFromSidePanel } from '../../component/sidepanel/open-from-side-panel';
import { usePrPage } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { PrChecksDialog } from '../../pr-checks-dialog';
import { createPrStackNavigation } from '../../primitives/create-pr-stack-navigation';
import {
  type PrListDensity,
  prFileCommentCounts,
  prVisibleChecks,
} from '../../primitives/pr-page-state';
import { toGithubKey } from '../../util/prKey';
import { PrCheckRunRow } from './pr-check-run-row';
import { PrDetailsSection } from './pr-details-section';

export { PrDetailsSection } from './pr-details-section';

import type { PrPageViewProps } from './pr-page-view-props';
import { PrReviewerSection } from './pr-reviewers';

type PrChecksDialogState = { open: boolean; trigger?: HTMLButtonElement };

export function PrListRow(props: {
  as?: 'div' | 'button';
  onClick?: (event: MouseEvent) => void;
  'aria-current'?: 'page';
  'aria-busy'?: boolean;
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
      aria-current={props['aria-current']}
      aria-busy={props['aria-busy']}
      class={cn(
        'flex min-w-0 items-center gap-2 text-sm',
        props.density === 'touch' ? 'min-h-11' : 'min-h-7.5',
        props.class
      )}
    >
      {props.children}
    </Dynamic>
  );
}

export function PrChecksList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
  spacious?: boolean;
  onViewAll?: (trigger: HTMLButtonElement) => void;
}) {
  const { actions } = usePrPage();
  const [dialog, setDialog] = createStore<PrChecksDialogState>({ open: false });
  const checks = () => props.page.pullRequest.checks ?? [];
  const [list, setList] = createSignal<HTMLDivElement>();
  const visible = createMemo(() => prVisibleChecks(checks(), false));
  return (
    <div
      ref={setList}
      class={cn('flex flex-col', props.spacious ? 'gap-2' : '-mx-2')}
    >
      <For
        each={visible()}
        fallback={
          <Show when={checks().length === 0}>
            <PrListRow
              density={props.density}
              class={props.spacious ? undefined : 'px-2'}
            >
              <span class="text-ink-muted">{t('prPage.noChecks')}</span>
            </PrListRow>
          </Show>
        }
      >
        {(check) => (
          <PrCheckRunRow
            check={check}
            density={props.density === 'touch' ? 'touch' : 'compact'}
            actions={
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
            }
          />
        )}
      </For>
      <Show when={checks().length > 0 || !!props.onViewAll}>
        <PrListRow
          as="button"
          density={props.density}
          class={cn(
            'justify-start rounded-lg px-2 text-ink-muted not-touch:hover:bg-hover focus-visible:bg-hover focus-visible:outline-2 focus-visible:outline-accent',
            props.spacious && 'min-h-9 px-3 touch:min-h-11'
          )}
          onClick={() => {
            const trigger = list()?.lastElementChild;
            if (props.onViewAll && trigger instanceof HTMLButtonElement) {
              props.onViewAll(trigger);
              return;
            }
            setDialog({
              open: true,
              trigger:
                trigger instanceof HTMLButtonElement ? trigger : undefined,
            });
          }}
        >
          <CaretRight class="size-4 shrink-0" />
          {t('prPage.viewAllChecks')}
        </PrListRow>
      </Show>
      <Show when={dialog.open}>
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

export function PrStackList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
  onOpen?: () => void;
}) {
  const open = useOpenFromSidePanel();
  const context = usePrPage();
  const flow = useFlow();
  // The by-source endpoint authorizes every matching mapping. Use only known or
  // already-cached IDs here; source-context refresh supplies newly synced IDs.
  const navigation = createPrStackNavigation({
    page: () => props.page,
    account: () => context.account?.(),
    resolve: (ref) =>
      flow.task(
        'pr.stack.resolve',
        async () => getCachedPullRequestByGithubKey(toGithubKey(ref))?.id
      ),
    open: (id, newSplit) => {
      props.onOpen?.();
      open({ type: 'pr', id }, newSplit);
    },
    unavailable: () => toast.failure(t('prPage.prDetailsLoadError')),
  });
  return (
    <div
      class={cn(
        'flex flex-col',
        props.density === 'touch' ? '-mx-3' : '-mx-1.25'
      )}
    >
      <For each={props.page.stack?.items}>
        {(item) => (
          <PrListRow
            as="button"
            density={props.density}
            aria-current={item.id === props.page.id ? 'page' : undefined}
            aria-busy={navigation.opening() === item.id}
            class={cn(
              'rounded-md text-left not-touch:hover:bg-hover focus-visible:bg-hover focus-visible:outline-2 focus-visible:outline-accent',
              props.density === 'touch' ? 'p-3' : 'p-1.25',
              item.id === props.page.id && 'bg-hover'
            )}
            onClick={(event) =>
              fireAndForget(
                navigation.open(item, event.shiftKey),
                'pr-stack-open'
              )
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
  showDuplicatePaths?: boolean;
}) {
  const { model } = useChanges();
  const duplicateNames = createMemo(() => {
    const names = new Set<string>();
    const duplicates = new Set<string>();
    for (const file of model.files()) {
      const name = file.path.split('/').at(-1) ?? file.path;
      if (names.has(name)) duplicates.add(name);
      names.add(name);
    }
    return duplicates;
  });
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
              <Show
                when={
                  props.showDuplicatePaths &&
                  duplicateNames().has(file.path.split('/').at(-1) ?? file.path)
                }
              >
                <span class="text-ink-muted">
                  {' '}
                  {file.path.includes('/')
                    ? file.path.slice(0, file.path.lastIndexOf('/'))
                    : '.'}
                </span>
              </Show>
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
  agentSessions?: PrPageViewProps['agentSessions'];
  references?: PrPageViewProps['references'];
  onNavigate?: () => void;
}) {
  const { model } = useChanges();
  return (
    <div
      class="flex min-w-0 flex-col gap-5 px-4 py-2"
      style={{ '--sidebar-item-inset': '0px' }}
    >
      <PrDetailsSection
        title={t('prPage.checks')}
        open={props.checksOpen}
        onOpenChange={props.onChecksOpenChange}
        sectionRef={props.checksRef}
      >
        <PrChecksList page={props.page} />
      </PrDetailsSection>
      <Show when={props.page.reviewers || props.page.requestedReviewers}>
        <PrReviewerSection page={props.page} />
      </Show>
      <Show when={props.page.stack}>
        <PrDetailsSection
          title={t('prPage.stack')}
          summary={t('prPage.stackPosition', {
            count: props.page.stack?.position ?? 0,
            total: props.page.stack?.total ?? 0,
          })}
        >
          <PrStackList page={props.page} onOpen={props.onNavigate} />
        </PrDetailsSection>
      </Show>
      <Show when={props.page.pullRequest.labels?.length}>
        <PrDetailsSection title={t('prPage.labels')}>
          <PrLabelList page={props.page} />
        </PrDetailsSection>
      </Show>
      <Show when={props.agentSessions}>
        {(renderSessions) =>
          renderSessions()(
            (headerAction, content) => (
              <PrDetailsSection
                title={t('prPage.sessions')}
                headerAction={headerAction}
              >
                {content}
              </PrDetailsSection>
            ),
            props.onNavigate
          )
        }
      </Show>
      <Show when={model.files().length}>
        <PrDetailsSection
          title={t('prPage.files')}
          summary={
            <DiffCounts
              additions={props.page.pullRequest.additions ?? 0}
              deletions={props.page.pullRequest.deletions ?? 0}
            />
          }
        >
          <PrFileList page={props.page} onFile={props.onFile} />
        </PrDetailsSection>
      </Show>
      <Show when={props.page.links?.tasks.length}>
        <PrDetailsSection
          title={t('prPage.linkedWork')}
          count={props.page.links?.tasks.length}
        >
          <PrLinkedWorkList page={props.page} onTask={props.onTask} />
        </PrDetailsSection>
      </Show>
      <Show when={props.references}>
        {(renderReferences) =>
          renderReferences()(
            (count, content) => (
              <PrDetailsSection title={t('prPage.references')} count={count()}>
                {content}
              </PrDetailsSection>
            ),
            props.onNavigate
          )
        }
      </Show>
    </div>
  );
}

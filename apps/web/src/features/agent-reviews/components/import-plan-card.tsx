import { isMobile } from '@core/mobile/isMobile';
import IconAsana from '@icon/import/asana.svg';
import { ClickUpIcon } from '@icon/import/clickup-icon';
import IconGoogleDrive from '@icon/import/google-drive.svg';
import IconHubSpot from '@icon/import/hubspot.svg';
import IconJira from '@icon/import/jira.svg';
import IconNotion from '@icon/import/notion.svg';
import IconLinear from '@icon/mcp-linear.svg';
import IconAddressBook from '@icon/system/regular/address-book.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import type { RunErrorKind } from '@service-cognition/import';
import { ActionDialogShell } from '@ui/components/ActionDialogShell';
import { Button } from '@ui/components/Button';
import { Card } from '@ui/components/Card';
import { Dialog } from '@ui/components/Dialog';
import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { createMemo, createSignal, For, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import {
  failureCopy,
  type ImportDraft,
  type ImportedCopy,
  type ImportPlanEntry,
  type ImportPlanNode,
  type ImportProgress,
  type ImportReviewPhase,
  type ImportTotal,
  type ImportVolume,
  isCrmSource,
  omissionCountLabel,
  omissionTotals,
  sourceLabel,
  volumeLabel,
} from '../core/import-plan';
import { ImportPlanRow } from './import-plan-row';
import { ImportReportDetails } from './import-report-details';

function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

function ProgressBar(props: { done: number; total: number }) {
  const percent = () =>
    props.total > 0 ? Math.round((props.done / props.total) * 100) : 0;
  return (
    <div
      role="progressbar"
      aria-label="Import progress"
      aria-valuemin={0}
      aria-valuemax={props.total}
      aria-valuenow={props.done}
      class="h-1.5 w-full overflow-hidden rounded-full bg-edge-muted"
    >
      <div
        class="h-full rounded-full bg-accent transition-[width]"
        style={{ width: `${percent()}%` }}
      />
    </div>
  );
}

function failedItemSentence(count: number) {
  return `${count}\u00a0${count === 1 ? 'item' : 'items'} couldn’t be imported.`;
}

/** A failed plan or write: a plain first line, then what happened, muted. */
function Failure(props: {
  stage: 'plan' | 'write';
  source: ImportDraft['source'];
  errorKind: RunErrorKind | null;
  /** Labelled `Dismissed` too, once the owner dismissed it. */
  dismissed: boolean;
}) {
  const copy = () => failureCopy(props.stage, props.source, props.errorKind);
  return (
    <div role="alert" class="flex min-w-0 flex-col gap-0.5">
      <p class="text-sm text-failure">
        {copy().headline}
        <Show when={props.dismissed}>
          <span class="text-ink-muted"> Dismissed.</span>
        </Show>
      </p>
      <Show when={copy().detail}>
        {(detail) => (
          <p class="line-clamp-3 min-w-0 text-xs text-ink-muted wrap-break-word">
            {detail()}
          </p>
        )}
      </Show>
    </div>
  );
}

function PhaseStatus(props: {
  source: ImportDraft['source'];
  phase: ImportReviewPhase;
  progress: ImportProgress | undefined;
}) {
  const imported = () => props.progress?.imported ?? 0;
  const outcome = () => {
    if (isCrmSource(props.source)) {
      return `Imported ${plural(imported(), 'object')}`;
    }
    if (props.source === 'google_drive') {
      return `Imported ${plural(imported(), 'item')}`;
    }
    const confirmed = props.progress?.confirmed;
    const failures =
      props.progress?.failureCount ?? props.progress?.failures.length ?? 0;
    const failed = failures > 0 ? ` ${failedItemSentence(failures)}` : '';
    if (!confirmed) {
      // Without confirmed counts, say how many of the planned objects made it.
      return failures > 0
        ? `Imported ${imported()} of ${plural(imported() + failures, 'object')}`
        : `Imported ${plural(imported(), 'object')}`;
    }
    const parts = [
      confirmed.documents > 0 ? plural(confirmed.documents, 'page') : '',
      confirmed.databases > 0
        ? `${plural(confirmed.databases, 'database')} (${plural(confirmed.databaseRows - (confirmed.partialDatabaseRows ?? 0), 'row')})`
        : '',
      confirmed.taskLists > 0
        ? `${plural(confirmed.taskLists, 'task list')} (${plural(confirmed.tasks - (confirmed.partialTasks ?? 0), 'task')})`
        : '',
    ].filter(Boolean);
    const volume = new Intl.ListFormat('en', { type: 'conjunction' }).format(
      parts
    );
    const leftOut = omissionTotals(props.progress?.details);
    const needsYou = omissionTotals(props.progress?.details, 'by_hand');
    const written = volume ? `Imported ${volume}.` : 'Nothing was imported.';
    const choices =
      leftOut.total > 0 ? ` ${omissionCountLabel(leftOut)} left out.` : '';
    const byHand =
      needsYou.total > 0
        ? ` ${omissionCountLabel(needsYou)} ${needsYou.total === 1 ? 'needs' : 'need'} you.`
        : '';
    return written + choices + byHand + failed;
  };
  const total = () =>
    imported() +
    (props.progress?.waiting ?? 0) +
    (props.progress?.writing ?? 0);
  // Rebuild only when the phase changes, not on every progress tick.
  const kind = createMemo(() => props.phase.kind);
  const error = () =>
    props.phase.kind === 'unknown' ? props.phase.error : null;
  const writeFailure = () =>
    props.phase.kind === 'failed' ? props.phase.errorKind : null;
  const planFailure = () =>
    match(props.phase)
      .with({ kind: 'planFailed' }, ({ errorKind }) => ({
        errorKind,
        dismissed: false,
      }))
      .with({ kind: 'dismissed' }, ({ planFailure }) =>
        planFailure
          ? { errorKind: planFailure.errorKind, dismissed: true }
          : null
      )
      .otherwise(() => null);
  return (
    <>
      {match(kind())
        .returnType<JSX.Element>()
        .with('preparing', () => (
          <p role="status" class="text-xs text-ink-muted">
            Preparing the import plan…
          </p>
        ))
        .with('planning', 'plan', () => null)
        .with('starting', () => (
          <p role="status" class="text-xs text-ink-muted">
            Starting the import…
          </p>
        ))
        .with('importing', () => (
          <div class="flex flex-col gap-1.5">
            <ProgressBar done={imported()} total={total()} />
            <p role="status" class="text-xs text-ink-muted">
              {imported()} of {total()} imported
              <Show when={(props.progress?.writing ?? 0) > 0}>
                {' '}
                · {props.progress?.writing} writing
              </Show>
            </p>
          </div>
        ))
        .with('completed', () => (
          <p role="status" class="text-sm text-ink">
            {outcome()}
            <Show when={!props.progress?.details && props.progress?.error}>
              {(error) => <span class="text-failure"> — {error()}</span>}
            </Show>
          </p>
        ))
        .with('stopped', () => (
          <p role="status" class="text-sm text-ink">
            Import stopped —{' '}
            {plural(
              imported(),
              isCrmSource(props.source) ? 'imported object' : 'imported item'
            )}{' '}
            {imported() === 1 ? 'stays' : 'stay'}
          </p>
        ))
        .with('failed', () => (
          <Failure
            stage="write"
            source={props.source}
            errorKind={writeFailure()}
            dismissed={false}
          />
        ))
        .with('planFailed', 'dismissed', () => (
          <Show
            when={planFailure()}
            fallback={
              <p role="status" class="text-sm text-ink-muted">
                Dismissed — nothing was imported
              </p>
            }
          >
            {(failure) => (
              <Failure
                stage="plan"
                source={props.source}
                errorKind={failure().errorKind}
                dismissed={failure().dismissed}
              />
            )}
          </Show>
        ))
        .with('unknown', () => (
          <p role="alert" class="text-sm text-failure">
            {error() ??
              'The import may not have started. Check Macro before trying again.'}
          </p>
        ))
        .exhaustive()}
    </>
  );
}

/** Objects a teammate already imported; this import links to their copies. */
function AlreadyInMacro(props: {
  summary: string;
  entries: (ImportPlanEntry & { alreadyImported: ImportedCopy })[];
  entityHref: (copy: ImportedCopy) => string | undefined;
  onOpenEntity: (copy: ImportedCopy, event: MouseEvent) => void;
}) {
  const [expanded, setExpanded] = createSignal(false);
  return (
    <section aria-label="Already in Macro" class="flex min-w-0 flex-col gap-1">
      <button
        type="button"
        class="flex min-w-0 items-center gap-1.5 self-start rounded-sm text-left text-xs text-ink-muted touch:min-h-[44px] not-touch:hover:text-ink"
        aria-expanded={expanded()}
        onClick={() => setExpanded(!expanded())}
      >
        <CaretDown
          class={cn(
            'size-3 shrink-0 transition-transform',
            !expanded() && '-rotate-90'
          )}
        />
        <span class="min-w-0 wrap-break-word">{props.summary}</span>
      </button>
      <Show when={expanded()}>
        <ul class="flex min-w-0 flex-col gap-0.5 pl-4.5">
          <For each={props.entries}>
            {(entry) => {
              const title = () => entry.title || 'Untitled';
              const href = () => props.entityHref(entry.alreadyImported);
              return (
                <li class="flex min-w-0 flex-wrap items-baseline gap-x-1.5 py-1 text-sm touch:min-h-[44px]">
                  <Show
                    when={href()}
                    fallback={<span class="min-w-0 truncate">{title()}</span>}
                  >
                    {(link) => (
                      <a
                        href={link()}
                        class="min-w-0 truncate text-ink underline decoration-edge underline-offset-2 not-touch:hover:decoration-ink"
                        onMouseDown={(event) => event.preventDefault()}
                        onClick={(event) => {
                          event.preventDefault();
                          props.onOpenEntity(entry.alreadyImported, event);
                        }}
                      >
                        {title()}
                      </a>
                    )}
                  </Show>
                  <span class="min-w-0 truncate text-xs text-ink-muted">
                    by {entry.alreadyImported.by}
                  </span>
                </li>
              );
            }}
          </For>
        </ul>
      </Show>
    </section>
  );
}

type ImportPlanCardProps = {
  source?: ImportDraft['source'];
  title: string;
  summary: string;
  /** e.g. "12 shared with your team · 3 only you". */
  sharingSummary: string;
  /** What the plan holds per kind. */
  totals: ImportTotal[];
  /** What planning is doing, while the plan is still being made. */
  planningStatus: string;
  alreadyInMacroSummary: string;
  /** Objects a teammate already imported, left out of the plan tree. */
  alreadyInMacro: (ImportPlanEntry & { alreadyImported: ImportedCopy })[];
  /** Where a teammate's copy opens; `undefined` when it cannot be linked. */
  entityHref: (copy: ImportedCopy) => string | undefined;
  onOpenEntity: (copy: ImportedCopy, event: MouseEvent) => void;
  phase: ImportReviewPhase;
  progress: ImportProgress | undefined;
  nodes: ImportPlanNode[];
  hasPlan: boolean;
  /** The plan's objects are still loading, so an empty plan isn't known yet. */
  planLoading?: boolean;
  isCollapsed: (id: string) => boolean;
  isShowingRows: (id: string) => boolean;
  isExcluded: (id: string) => boolean;
  isCopyOverride?: (id: string) => boolean;
  isShared: (id: string) => boolean;
  /** The viewer may trim, approve, and stop this import. */
  canAct: boolean;
  /** Trimming and approving are open. */
  editable: boolean;
  /** Dismissing is open: the plan is ready, or failed. */
  dismissable: boolean;
  /** The agent approved it because the owner told it to in chat. */
  startedByAgent: boolean;
  working: boolean;
  stopping: boolean;
  count: number;
  volume: ImportVolume;
  alert?: string;
  onReload?: () => void;
  onToggleExpanded: (id: string) => void;
  onToggleRows: (id: string) => void;
  onIncludedChange: (id: string, included: boolean) => void;
  onSharedChange: (id: string, shared: boolean) => void;
  onApprove: () => void;
  onDismiss: () => void;
  onStop: () => void;
  /** Runs the source's connect flow again; absent where it can't. */
  onReconnect?: () => void;
  /** The connect flow is open. */
  reconnecting?: boolean;
};

/** What the plan holds per kind, e.g. "Databases 18 (405 rows)". */
function PlanTotals(props: { totals: ImportTotal[] }) {
  return (
    <Show when={props.totals.length > 0}>
      <dl
        aria-label="Plan totals"
        class="flex min-w-0 flex-wrap gap-x-4 gap-y-1 text-xs"
      >
        <For each={props.totals}>
          {(total) => (
            <div class="flex items-baseline gap-1">
              <dt class="text-ink-muted">{total.label}</dt>
              <dd class="text-ink">{total.value}</dd>
            </div>
          )}
        </For>
      </dl>
    </Show>
  );
}

/**
 * The plan and its progress. The card shows it in a short scrolling list;
 * `full` shows the whole tree in the full review.
 */
function PlanContents(
  props: ImportPlanCardProps & { full: boolean; onOpenFull?: () => void }
) {
  const choosing = () => props.phase.kind === 'plan';
  const planning = () => props.phase.kind === 'planning';
  const running = () =>
    props.phase.kind === 'starting' || props.phase.kind === 'importing';
  const failures = () => props.progress?.failures ?? [];
  // A failed plan has nothing to approve, and a dismissed one nothing left to
  // do, so neither shows its summary or rows (which would read 'Waiting').
  const planFailed = () =>
    props.phase.kind === 'planFailed' || props.phase.kind === 'dismissed';
  const reconnect = () =>
    match(props.phase)
      .with(
        { kind: 'planFailed' },
        { kind: 'failed' },
        ({ errorKind }) =>
          failureCopy('plan', props.source ?? 'notion', errorKind).reconnect
      )
      .otherwise(() => false);
  const details = () =>
    props.phase.kind === 'completed' ||
    ((props.phase.kind === 'failed' || props.phase.kind === 'stopped') &&
      props.progress?.confirmed)
      ? props.progress?.details
      : undefined;
  return (
    <>
      <header class="flex min-w-0 flex-col gap-0.5">
        <span class="text-ink-muted" aria-hidden="true">
          {match(props.source ?? 'notion')
            .with('notion', () => <IconNotion class="size-4" />)
            .with('linear', () => <IconLinear class="size-4" />)
            .with('jira', () => <IconJira class="size-4" />)
            .with('asana', () => <IconAsana class="size-4" />)
            .with('hubspot', () => <IconHubSpot class="size-4" />)
            .with('attio', () => <IconAddressBook class="size-4" />)
            .with('clickup', () => <ClickUpIcon class="size-4" />)
            .with('google_drive', () => <IconGoogleDrive class="size-4" />)
            .exhaustive()}
        </span>
        <Show
          when={props.full}
          fallback={
            <h3 class="text-sm font-semibold text-ink">{props.title}</h3>
          }
        >
          <ActionDialogShell.Title>{props.title}</ActionDialogShell.Title>
        </Show>
        <Show when={props.summary && !planFailed() && !details()}>
          <p class="text-xs text-ink-muted">{props.summary}</p>
        </Show>
        <Show when={(choosing() || planning()) && props.sharingSummary}>
          <p class="text-xs text-ink-muted">{props.sharingSummary}</p>
        </Show>
      </header>
      <Show when={!planFailed() && !details()}>
        <PlanTotals totals={props.totals} />
        <Show
          when={
            (choosing() || planning() || running()) &&
            (props.source ?? 'notion') === 'notion' &&
            (props.volume.databases > 0 || props.volume.taskLists > 0)
          }
        >
          <p class="text-xs text-ink-muted">
            Row and task counts are estimates.
          </p>
        </Show>
      </Show>
      <Show when={!details() && props.progress?.warnings?.length}>
        <details open={!isMobile()} class="min-w-0 text-xs text-ink-muted">
          <summary class="min-h-11 content-center">
            {plural(props.progress?.warnings?.length ?? 0, 'notice')}
          </summary>
          <ul aria-label="Import warnings" class="wrap-break-word">
            <For each={props.progress?.warnings}>
              {(warning) => <li>{warning}</li>}
            </For>
          </ul>
        </details>
      </Show>
      <Show when={props.alert}>
        <div class="flex flex-wrap items-center gap-2">
          <p role="alert" class="text-sm text-failure">
            {props.alert}
          </p>
          <Show when={props.onReload}>
            {(reload) => (
              <Button
                variant="secondary"
                size="sm"
                disabled={props.working}
                onClick={() => reload()()}
              >
                Reload saved review
              </Button>
            )}
          </Show>
        </div>
      </Show>
      <Show
        when={planning()}
        fallback={
          <PhaseStatus
            source={props.source ?? 'notion'}
            phase={props.phase}
            progress={props.progress}
          />
        }
      >
        <p role="status" class="text-xs text-ink-muted">
          {props.planningStatus}
        </p>
      </Show>
      <Show when={details()}>
        {(report) => (
          <ImportReportDetails
            details={report()}
            failures={failures()}
            failureCount={props.progress?.failureCount ?? failures().length}
            confirmed={props.progress?.confirmed}
            error={
              props.phase.kind === 'stopped'
                ? null
                : (props.progress?.error ?? null)
            }
          />
        )}
      </Show>
      <Show when={props.startedByAgent}>
        <p class="text-xs text-ink-muted">
          {props.canAct
            ? 'Started by the agent at your request'
            : "Started by the agent at the owner's request"}
        </p>
      </Show>
      <Show
        when={props.hasPlan && !planFailed()}
        fallback={
          <Show when={!planning() && !planFailed()}>
            <Show
              when={!props.planLoading}
              fallback={
                <Skeleton.Root
                  label="Loading the import plan"
                  class="flex flex-col"
                >
                  <For each={[160, 120, 200, 140, 96]}>
                    {(width, index) => (
                      <span
                        class="flex h-7 items-center gap-2"
                        classList={{ 'pl-5': index() % 2 === 1 }}
                      >
                        <Skeleton.Box radius="sm" class="size-4" />
                        <Skeleton.Line size="xs" width={width} />
                      </span>
                    )}
                  </For>
                </Skeleton.Root>
              }
            >
              <p class="text-xs text-ink-muted">
                {props.alreadyInMacro.length > 0
                  ? 'Everything shared by this source is already in Macro.'
                  : 'The plan has no items to show.'}
              </p>
            </Show>
          </Show>
        }
      >
        <ul
          aria-label="Import plan"
          class={cn(
            'min-w-0 overflow-x-hidden',
            props.full
              ? 'min-h-0 flex-1 overflow-y-auto'
              : 'max-h-80 overflow-y-auto'
          )}
        >
          <For each={props.nodes}>
            {(node) => (
              <ImportPlanRow
                node={
                  props.isCopyOverride?.(node.id)
                    ? { ...node, decision: 'copy', reason: null }
                    : node
                }
                source={props.source}
                collapsed={props.isCollapsed(node.id)}
                showingRows={props.isShowingRows(node.id)}
                excluded={props.isExcluded(node.id)}
                shared={props.isShared(node.id)}
                choosing={(choosing() || planning()) && props.canAct}
                disabled={!props.editable}
                showStatus={
                  !choosing() && !planning() && props.phase.kind !== 'preparing'
                }
                showRowEstimate={!details() || !props.progress?.confirmed}
                onToggleExpanded={() => props.onToggleExpanded(node.id)}
                onToggleRows={() => props.onToggleRows(node.id)}
                onIncludedChange={(included) =>
                  props.onIncludedChange(node.id, included)
                }
                onSharedChange={(shared) =>
                  props.onSharedChange(node.id, shared)
                }
              />
            )}
          </For>
        </ul>
        <Show when={props.onOpenFull}>
          {(open) => (
            <Button
              variant="ghost"
              size="sm"
              class="self-start"
              onClick={() => open()()}
            >
              Open full review
            </Button>
          )}
        </Show>
      </Show>
      <Show when={props.alreadyInMacro.length > 0 && !planFailed()}>
        <AlreadyInMacro
          summary={props.alreadyInMacroSummary}
          entries={props.alreadyInMacro}
          entityHref={props.entityHref}
          onOpenEntity={props.onOpenEntity}
        />
      </Show>
      <Show when={!details() && failures().length > 0}>
        <section aria-label="Failures" class="flex flex-col gap-1">
          <h4 class="text-xs font-medium text-ink-muted">
            {isCrmSource(props.source) || props.source === 'google_drive'
              ? `${plural(
                  props.progress?.failureCount ?? failures().length,
                  isCrmSource(props.source) ? 'object' : 'item'
                )} couldn't be imported`
              : failedItemSentence(
                  props.progress?.failureCount ?? failures().length
                )}
          </h4>
          <ul class="flex flex-col gap-0.5">
            <For each={failures()}>
              {(failure) => (
                <li class="min-w-0 text-xs text-ink-muted wrap-break-word">
                  <span class="text-ink">{failure.title || 'Untitled'}</span>
                  <Show when={failure.reason}> — {failure.reason}</Show>
                </li>
              )}
            </For>
          </ul>
        </section>
      </Show>
      <Show when={props.canAct && (choosing() || planning())}>
        <footer class="flex flex-wrap items-center justify-end gap-2">
          <p class="mr-auto min-w-0 text-xs text-ink-muted">
            You can stop the import while it runs; anything already imported
            stays.
          </p>
          <Button
            variant="ghost"
            size="sm"
            disabled={!props.dismissable}
            onClick={() => props.onDismiss()}
          >
            Dismiss
          </Button>
          <Button
            variant={props.full ? 'primary' : 'secondary'}
            size="sm"
            disabled={!props.editable || props.count === 0}
            onClick={() => props.onApprove()}
          >
            {planning()
              ? 'Import'
              : `Import ${volumeLabel(props.volume, props.source)}`}
          </Button>
        </footer>
      </Show>
      <Show
        when={
          props.canAct && (props.phase.kind === 'planFailed' || reconnect())
        }
      >
        <footer class="flex flex-wrap justify-end gap-2">
          <Show when={props.phase.kind === 'planFailed'}>
            <Button
              variant="ghost"
              size="sm"
              disabled={!props.dismissable}
              onClick={() => props.onDismiss()}
            >
              Dismiss
            </Button>
          </Show>
          <Show when={reconnect() && props.onReconnect}>
            {(onReconnect) => (
              <Button
                variant="primary"
                size="sm"
                disabled={props.reconnecting}
                onClick={() => onReconnect()()}
              >
                Reconnect {sourceLabel(props.source ?? 'notion')}
              </Button>
            )}
          </Show>
        </footer>
      </Show>
      <Show when={props.canAct && running()}>
        <footer class="flex justify-end">
          <Button
            variant="danger"
            size="sm"
            disabled={props.stopping}
            onClick={() => props.onStop()}
          >
            {props.stopping ? 'Stopping…' : 'Stop'}
          </Button>
        </footer>
      </Show>
    </>
  );
}

/**
 * A Notion workspace import plan: filled in while it is planned, trimmed
 * and approved, then its progress. "Open full review" shows the whole plan
 * in a dialog, a full-height sheet on phones.
 */
export function ImportPlanCard(props: ImportPlanCardProps) {
  const [full, setFull] = createSignal(false);
  return (
    <>
      <Card variant="filled" depth={3} class="my-3 gap-3 p-3">
        <PlanContents
          {...props}
          full={false}
          onOpenFull={() => setFull(true)}
        />
      </Card>
      <Dialog open={full()} onOpenChange={setFull}>
        <ActionDialogShell class="h-[85dvh] max-h-[85dvh] mobile:h-auto mobile:max-h-none">
          <ActionDialogShell.Body class="flex min-h-0 flex-1 flex-col gap-3 space-y-0">
            <PlanContents {...props} full />
          </ActionDialogShell.Body>
        </ActionDialogShell>
      </Dialog>
    </>
  );
}

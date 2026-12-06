import { t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import type { RunTotal } from '@service-scheduled-action/generated/schemas';
import { Button, cn, Tabs } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  createMemo,
  For,
  type JSX,
  Match,
  onCleanup,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { match } from 'ts-pattern';
import { RunDetail } from '../components/routine-run-detail';
import { MoreSkippedRow, RunListRow } from '../components/run-list-row';
import { dayLabel, runSummaryLine, runTime } from '../components/run-text';
import { HeavyRunRow } from '../components/usage-summary';
import { shortDay } from '../components/usage-text';
import type { HistoryMetadata } from '../context/history';
import type { HistoryRecord, HistoryResource } from '../core/history';
import type { StepDraft } from '../core/routine-steps';
import { type RunItem, runItem, runItemTitle } from '../core/run-start';
import {
  defaultRun,
  filterCounts,
  foldedWith,
  foldReach,
  foldSkips,
  matchesFilter,
  pageEnd,
  RUN_FILTERS,
  type RunFilter,
  type RunListEntry,
  runSteps,
  stepTitle,
} from '../core/run-summary';
import { runDays, runOutcome } from '../core/step-history';

export type { HistoryMetadata } from '../context/history';
export type { HistoryRecord } from '../core/history';

/** Runs listed before "Load more runs", and how many more each press shows. */
const PAGE_SIZE = 50;
/** How long a released press waits for its click before the list moves on. */
const CLICK_WAIT_MS = 1000;
/**
 * How far from a press's release its click can land, about a fingertip: a
 * browser moves a tap's click onto the nearest thing that takes one.
 */
const CLICK_REACH_PX = 40;

/** A pointer pressing in the runs list. */
type Press = {
  pointer: number;
  /** When it went down, telling one press of a pointer from the next. */
  at: number;
  /** What it went down on. */
  target: Element;
  /** Where it was let go, once it was; its click lands there. */
  release?: { x: number; y: number };
};

/** Whether `click` is the click that ends `press`. */
function clickOf(press: Press, click: MouseEvent): boolean {
  if (!press.release) return false;
  if (click.target instanceof Node && press.target.contains(click.target))
    return true;
  const { x, y } = press.release;
  return Math.hypot(click.clientX - x, click.clientY - y) <= CLICK_REACH_PX;
}

type RoutineHistoryProps = {
  records: readonly HistoryRecord[];
  isPending: boolean;
  createChatMetadata: (id: string) => Accessor<HistoryMetadata>;
  createAgentMetadata: (id: string) => Accessor<HistoryMetadata>;
  /** Opens a run's conversation, here or in a new split. */
  onOpen: (resource: HistoryResource, newSplit: boolean) => void;
  /** Offer new splits; phones open everything in place. */
  splits?: boolean;
  /** The steps of the configuration a run used, when the routine still has it. */
  stepsOf?: (record: HistoryRecord) => StepDraft[] | undefined;
  /** What started a run, in a few words. */
  describeTrigger?: (record: HistoryRecord) => string | undefined;
  /** A run's header line: what started it, when, and since when. */
  describeStart?: (record: HistoryRecord) => string | undefined;
  /** Opens a routine the run created. */
  onOpenRoutine?: (id: string) => void;
  /** Opens the item an event run was about. */
  onOpenItem?: (item: RunItem, newSplit: boolean) => void;
  /** What the routine and its runs spent on AI; absent while usage is off. */
  usage?: HistoryUsage;
};

/** The runs list's usage: its summary, and what each run spent. */
export type HistoryUsage = {
  /** The usage summary shows in place of a run. */
  summaryOpen: boolean;
  onSummaryOpen: (open: boolean) => void;
  /** The list's pinned row that opens the summary. */
  row: (state: { selected: boolean; onSelect: () => void }) => JSX.Element;
  /** The summary, given a row for each of its heaviest runs. */
  summary: (
    runRow: (run: RunTotal, usage: string) => JSX.Element
  ) => JSX.Element;
  /** What a run spent, under its time; undefined while unknown. */
  runUsage: (runId: Accessor<string>) => Accessor<string | undefined>;
  /** At the end of a run's header line. */
  runAside: (record: HistoryRecord) => JSX.Element;
};

/** What a run is called when nothing better names it: what started it, or its first step. */
function plainTitle(
  record: HistoryRecord,
  history: RoutineHistoryProps
): string {
  const trigger = history.describeTrigger?.(record);
  if (trigger) return trigger;
  const [first] = runSteps(record, history.stepsOf?.(record));
  const kind = first?.kind === 'ran' ? first.step.kind : first?.planned.kind;
  const title = first && kind ? stepTitle(first, kind) : undefined;
  return title ?? t('routineRuns.untitled');
}

/**
 * How a run reads: its title, absent while its conversation's name loads, and
 * its conversation while that can be opened.
 */
type RunNaming = (
  title: Accessor<string | undefined>,
  conversation: Accessor<HistoryResource | undefined>
) => JSX.Element;

/** The name of the item a run was about, when it recorded one. */
function itemTitle(record: HistoryRecord): string | undefined {
  return record.run && runItemTitle(record.run.start);
}

/**
 * A run's item or conversation name, while that loads, or the run's plain
 * title once the conversation is gone.
 */
function SessionTitle(props: {
  record: HistoryRecord;
  resource: HistoryResource;
  history: RoutineHistoryProps;
  children: RunNaming;
}) {
  const metadata =
    props.resource.type === 'chat'
      ? props.history.createChatMetadata(props.resource.id)
      : props.history.createAgentMetadata(props.resource.id);
  const title = () => {
    const item = itemTitle(props.record);
    if (item) return item;
    const current = metadata();
    if (current.status === 'pending') return undefined;
    const name = current.status === 'ready' ? current.entity.name.trim() : '';
    return name || plainTitle(props.record, props.history);
  };
  // Only a conversation known to exist opens; a deleted one has nothing to show.
  const conversation = () =>
    metadata().status === 'ready' ? props.resource : undefined;
  return <>{props.children(title, conversation)}</>;
}

/**
 * What a run is called: the item it was about, else its conversation's name,
 * else what started it. Only the run shown in full looks its conversation up
 * when the item names it; a row then offers the conversation unchecked.
 */
function RunTitle(props: {
  record: HistoryRecord;
  history: RoutineHistoryProps;
  /** Check the conversation exists even when the item names the run. */
  checkConversation?: boolean;
  children: RunNaming;
}) {
  // Keyed by the conversation, so a refetched run keeps its row.
  const lookup = () => {
    const resource = props.record.resource;
    if (!resource) return undefined;
    if (itemTitle(props.record) && !props.checkConversation) return undefined;
    return `${resource.type}:${resource.id}`;
  };
  return (
    <Show
      when={lookup()}
      keyed
      fallback={props.children(
        () =>
          itemTitle(props.record) ?? plainTitle(props.record, props.history),
        () => props.record.resource
      )}
    >
      {(_lookup) => {
        const resource = props.record.resource;
        // A metadata source that suspends holds this row, never the editor.
        return resource ? (
          <Suspense
            fallback={props.children(
              () => itemTitle(props.record),
              () => undefined
            )}
          >
            <SessionTitle
              record={props.record}
              resource={resource}
              history={props.history}
            >
              {props.children}
            </SessionTitle>
          </Suspense>
        ) : null;
      }}
    </Show>
  );
}

/** One run in the list, chosen to show beside it. */
function RunRow(props: {
  record: HistoryRecord;
  history: RoutineHistoryProps;
  selected: boolean;
  selectedByDefault: boolean;
  onSelect: (newSplit: boolean, conversation?: HistoryResource) => void;
}) {
  const summary = () => runSummaryLine(props.record);
  // Follows usage being turned on or off while the row is mounted; reads
  // made under the memo end with it. A skipped run's condition check is
  // billed to it, so it is read too; one that spent nothing shows nothing.
  const usage = createMemo(() => {
    const read = props.history.usage?.runUsage;
    const id = props.record.id;
    if (!read || !id) return undefined;
    return untrack(() => read(() => id));
  });
  return (
    <RunTitle record={props.record} history={props.history}>
      {(title, conversation) => (
        <RunListRow
          runId={props.record.id ?? undefined}
          outcome={runOutcome(props.record)}
          title={title()}
          summary={summary().text}
          failure={summary().failure}
          time={runTime(props.record)}
          usage={usage()?.()}
          selected={props.selected}
          selectedByDefault={props.selectedByDefault}
          onSelect={
            props.record.id
              ? (newSplit) => props.onSelect(newSplit, conversation())
              : undefined
          }
        />
      )}
    </RunTitle>
  );
}

function filterLabel(filter: RunFilter): string {
  return match(filter)
    .with('all', () => t('routineRuns.all'))
    .with('acted', () => t('routineRuns.acted'))
    .with('failed', () => t('routineRuns.failed'))
    .with('skipped', () => t('routineRuns.skipped'))
    .exhaustive();
}

/** A row of the list; a fold also says how many of its runs the page lists. */
type ListEntry =
  | Extract<RunListEntry, { kind: 'run' }>
  | (Extract<RunListEntry, { kind: 'moreSkipped' }> & { listed: number });

/** A day of the list: its heading and its rows, keyed so rows survive a refetch. */
type ListDay = {
  key: string;
  label: string;
  entries: Record<string, ListEntry>;
  order: string[];
};

/**
 * Every run of a routine by day, filtered by how it ended, beside what the
 * chosen one did. Narrow panes show the list until a run is chosen.
 */
export function RoutineHistory(props: RoutineHistoryProps): JSX.Element {
  const [state, setState] = createStore({
    filter: 'all' as RunFilter,
    visible: PAGE_SIZE,
    /** The run someone chose; until then the newest that ran shows. */
    chosenId: undefined as string | undefined,
    /**
     * The run row focus last landed on in the list, or the newest run of the
     * fold row it landed on; the page keeps it until focus lands elsewhere.
     */
    focusedId: undefined as string | undefined,
    /**
     * Folded skips someone opened (true) or closed (false), by run; choosing
     * a run under Skipped opens its fold.
     */
    folds: {} as Record<string, boolean>,
    /**
     * Runs someone focused or chose that a fold forming never hides. Focus
     * under Skipped, where nothing folds, records nothing.
     */
    seen: {} as Record<string, true>,
    /**
     * Presses in the list, one per pointer, from going down until the click
     * after their release lands.
     */
    presses: [] as Press[],
  });
  // Presses hold the runs the list shows until their clicks land, so no row
  // moves under a pointer between the two. A touch's click comes a moment
  // after its release; a release no click follows lets go after a while.
  const records = createMemo<readonly HistoryRecord[]>(
    (held) => (state.presses.length ? held : props.records),
    props.records
  );
  const endPress = (pointer: number, at: number) =>
    setState('presses', (presses) =>
      presses.filter((press) => press.pointer !== pointer || press.at !== at)
    );
  /** Lets go of `press` at `event`, then waits a while for its click. */
  const awaitClick = (press: Press, event: MouseEvent) => {
    const release = { x: event.clientX, y: event.clientY };
    setState(
      'presses',
      (each) => each.pointer === press.pointer,
      'release',
      release
    );
    setTimeout(() => endPress(press.pointer, press.at), CLICK_WAIT_MS);
  };
  const hold = (event: PointerEvent) => {
    if (event.button > 0 || !(event.target instanceof Element)) return;
    const press: Press = {
      pointer: event.pointerId,
      at: event.timeStamp,
      target: event.target,
    };
    setState('presses', (presses) => [
      ...presses.filter((each) => each.pointer !== press.pointer),
      press,
    ]);
  };
  const pressEnded = (event: PointerEvent) => {
    const press = state.presses.find(
      (each) => each.pointer === event.pointerId
    );
    if (!press) return;
    if (event.type === 'pointercancel')
      return endPress(press.pointer, press.at);
    if (!press.release) awaitClick(press, event);
  };
  // A pointer's click (not a key's) ends the released presses it belongs to.
  // Window listeners hear it after the list's own handlers.
  const clicked = (event: MouseEvent) => {
    if (event.detail === 0) return;
    setState('presses', (presses) =>
      presses.filter((press) => !clickOf(press, event))
    );
  };
  // A context menu can take the release and click of the press that opened
  // it: the press of its pointer, or, when it names none, the one it is over.
  const menuOpened = (event: MouseEvent) => {
    const opener =
      event instanceof PointerEvent && event.pointerId >= 0
        ? event.pointerId
        : undefined;
    const target = event.target;
    for (const press of state.presses) {
      const opened =
        opener === undefined
          ? target instanceof Node && press.target.contains(target)
          : press.pointer === opener;
      if (opened && !press.release) awaitClick(press, event);
    }
  };
  const blurred = () => setState('presses', []);
  window.addEventListener('pointerup', pressEnded);
  window.addEventListener('pointercancel', pressEnded);
  window.addEventListener('click', clicked);
  window.addEventListener('contextmenu', menuOpened);
  window.addEventListener('blur', blurred);
  onCleanup(() => {
    window.removeEventListener('pointerup', pressEnded);
    window.removeEventListener('pointercancel', pressEnded);
    window.removeEventListener('click', clicked);
    window.removeEventListener('contextmenu', menuOpened);
    window.removeEventListener('blur', blurred);
  });
  const chooseFilter = (filter: RunFilter) =>
    setState({ filter, visible: PAGE_SIZE, focusedId: undefined });
  const counts = createMemo(() => filterCounts(records()));
  // The options keep their identity, so new counts never remake the filter
  // buttons and drop focus on one.
  const filterOptions = RUN_FILTERS.map((filter) => ({
    value: filter,
    get label() {
      return filterLabel(filter);
    },
    get count() {
      return filter === 'all' ? undefined : counts()[filter];
    },
  }));
  const filtered = createMemo(() =>
    records().filter((record) => matchesFilter(record, state.filter))
  );
  // Skips fold everywhere but under Skipped, which is asking for them.
  const folding = () => state.filter !== 'skipped';
  // Newer runs arriving never push the chosen or focused run off the page,
  // and the page never stops on the skip a fold follows.
  const visibleRecords = createMemo(() => {
    const records = filtered();
    const through = (id: string | undefined) =>
      id ? records.findIndex((record) => record.id === id) + 1 : 0;
    const end = Math.max(
      state.visible,
      through(state.chosenId),
      through(state.focusedId)
    );
    return records.slice(0, folding() ? pageEnd(records, end) : end);
  });
  const chosen = () =>
    state.chosenId
      ? visibleRecords().find((record) => record.id === state.chosenId)
      : undefined;
  // The usage summary takes the run's place while it is open.
  const summaryOpen = () => Boolean(props.usage?.summaryOpen);
  const selected = () =>
    summaryOpen() ? undefined : (chosen() ?? defaultRun(visibleRecords()));
  const isSelected = (record: HistoryRecord) =>
    Boolean(record.id) && selected()?.id === record.id;
  const remembered = (record: HistoryRecord) =>
    record.id ? state.folds[record.id] : undefined;
  const wasSeen = (record: HistoryRecord) =>
    Boolean(record.id && state.seen[record.id]);
  // A run someone focused or chose stays listed when newer skips fold the
  // ones around it: it and the runs above it stay ahead of the fold, so no
  // row moves under focus or the pointer. Closing a fold with it inside ends
  // that.
  const skipsLead = (after: readonly HistoryRecord[]) => {
    let lead = 0;
    for (const [index, record] of after.entries()) {
      if (remembered(record) !== undefined) break;
      if (wasSeen(record)) lead = index + 1;
    }
    return lead;
  };
  // A fold keeps what someone last did to it, read from its newest run that
  // remembers, so runs arriving or loading around it don't undo that; one
  // holding a seen run that was never closed in it opens.
  const skipsOpen = (folded: readonly HistoryRecord[]) => {
    if (
      folded.some((record) => wasSeen(record) && remembered(record) !== false)
    )
      return true;
    for (const record of folded) {
      const open = remembered(record);
      if (open !== undefined) return open;
    }
    return false;
  };
  // Folds are worked out past the page, through the skips it stops in, so
  // the page edge never changes a fold's runs or key; the list then shows
  // only the page's runs of each.
  const days = createMemo((): ListDay[] => {
    const records = filtered();
    const page = visibleRecords();
    const end = folding() ? foldReach(records, page.length) : page.length;
    const shown = new Set(page);
    return runDays(records.slice(0, end)).flatMap((day) => {
      const entries = foldSkips(
        day.records,
        skipsOpen,
        folding(),
        skipsLead
      ).flatMap((entry): ListEntry[] => {
        if (entry.kind === 'run') return shown.has(entry.record) ? [entry] : [];
        const listed = entry.records.filter((record) =>
          shown.has(record)
        ).length;
        return listed ? [{ ...entry, listed }] : [];
      });
      if (!entries.length) return [];
      return [
        {
          key: day.key,
          label: dayLabel(day.day),
          entries: Object.fromEntries(
            entries.map((entry) => [entry.key, entry])
          ),
          order: entries.map((entry) => entry.key),
        },
      ];
    });
  });
  const dayKeys = createMemo(() => days().map((day) => day.key));
  const toggleSkips = (folded: readonly HistoryRecord[], open: boolean) =>
    setState(
      'folds',
      Object.fromEntries(
        folded.flatMap((record) => (record.id ? [[record.id, open]] : []))
      )
    );
  let list: HTMLDivElement | undefined;
  let pinned: HTMLDivElement | undefined;
  // Focus on a fold row holds its newest run on the page, so newer runs
  // never take the row from under focus or a press.
  const trackFocus = (event: FocusEvent) => {
    const target = event.target as HTMLElement;
    const id = target.closest<HTMLElement>('[data-run-id]')?.dataset.runId;
    if (id) {
      setState('focusedId', id);
      if (folding()) setState('seen', id, true);
      return;
    }
    const key = target.closest<HTMLElement>('[data-fold-key]')?.dataset.foldKey;
    const fold = key
      ? days().find((day) => day.entries[key])?.entries[key]
      : undefined;
    const newest = fold?.kind === 'moreSkipped' ? fold.records[0]?.id : null;
    if (newest) setState('focusedId', newest);
  };
  // The last page takes its button away, so focus moves to the first run it
  // added, or to the closed fold that run joined.
  const loadMore = () => {
    const shown = visibleRecords().length;
    const first = filtered()[shown]?.id;
    const last = filtered().length <= shown + PAGE_SIZE;
    setState('visible', shown + PAGE_SIZE);
    if (!last || !first || !list) return;
    const marked = (attribute: string, value: string | undefined) =>
      [...(list?.querySelectorAll<HTMLElement>(`[${attribute}]`) ?? [])]
        .find((element) => element.getAttribute(attribute) === value)
        ?.querySelector('button');
    const fold = days()
      .flatMap((day) => Object.values(day.entries))
      .find(
        (entry) =>
          entry.kind === 'moreSkipped' &&
          entry.records.some((record) => record.id === first)
      );
    (
      marked('data-run-id', first) ?? marked('data-fold-key', fold?.key)
    )?.focus();
  };
  // On a narrow pane the summary replaces the list, hiding the row that
  // opened it (or a chip on another tab did), so focus moves to its heading;
  // beside the list, the row keeps it.
  const focusSummary = (pane: HTMLElement) => {
    const active = document.activeElement;
    const lost =
      !active ||
      active === document.body ||
      (active instanceof HTMLElement && active.getClientRects().length === 0);
    if (lost)
      pane.querySelector<HTMLElement>('[data-usage-summary-heading]')?.focus();
  };
  // Shift opens a run's conversation in a new split, as other lists do.
  const choose = (
    record: HistoryRecord,
    newSplit: boolean,
    conversation?: HistoryResource
  ) => {
    if (newSplit && props.splits && conversation)
      props.onOpen(conversation, true);
    else if (record.id) {
      props.usage?.onSummaryOpen(false);
      setState('chosenId', record.id);
      // Nothing folds under Skipped: a run chosen there opens the fold it is
      // in under All, as pressing that fold's row would, or is seen as one
      // chosen there would be.
      const folded = folding() ? [] : foldedWith(records(), record, skipsLead);
      if (folded.length) toggleSkips(folded, true);
      else setState('seen', record.id, true);
    }
  };
  const openIn = (resource: HistoryResource | undefined, newSplit: boolean) =>
    resource ? () => props.onOpen(resource, newSplit) : undefined;
  // A heavy run opens under All, where every run is listed.
  const openRun = (record: HistoryRecord) => {
    setState({ filter: 'all', focusedId: undefined });
    choose(record, false);
  };
  const heavyRunRow = (run: RunTotal, usage: string) => {
    const record = () => props.records.find((each) => each.id === run.runId);
    return (
      <Show
        when={record()}
        fallback={
          <HeavyRunRow
            outcome="succeeded"
            title={t('routineRuns.untitled')}
            usage={usage}
          />
        }
      >
        {(found) => (
          <RunTitle record={found()} history={props}>
            {(title) => (
              <HeavyRunRow
                outcome={runOutcome(found())}
                title={title()}
                day={
                  found().startedAt
                    ? shortDay(new Date(found().startedAt ?? ''))
                    : undefined
                }
                usage={usage}
                onOpen={() => openRun(found())}
              />
            )}
          </RunTitle>
        )}
      </Show>
    );
  };
  return (
    <div class="@container/runs flex min-h-0 flex-1">
      <div
        onPointerDown={hold}
        class={cn(
          'flex min-h-0 min-w-0 flex-col gap-2 overflow-y-auto px-2 py-2.5',
          selected() || summaryOpen()
            ? 'w-[26rem] shrink-0 border-r border-edge-muted @max-[720px]/runs:w-full @max-[720px]/runs:border-r-0'
            : 'flex-1',
          (chosen() || summaryOpen()) && '@max-[720px]/runs:hidden'
        )}
      >
        <Switch>
          <Match when={records().length === 0 && props.isPending}>
            <Skeleton.List
              label={t('routineRuns.loadingRuns')}
              variant="entity"
              count={5}
              class="mx-auto w-full max-w-3xl"
            />
          </Match>
          <Match when={records().length === 0}>
            <div
              role="status"
              class="px-4 py-16 text-center text-sm text-ink-muted"
            >
              {t('routineRuns.empty')}
            </div>
          </Match>
          <Match when={records().length}>
            <Tabs
              aria-label={t('routineRuns.filtersLabel')}
              variant="pills"
              size="sm"
              touch="pills"
              class={cn('px-1.5', !selected() && 'mx-auto w-full max-w-3xl')}
              value={state.filter}
              onChange={chooseFilter}
              options={filterOptions}
            />
            <Show when={props.usage}>
              {(usage) => (
                // Above the filters beside a run; under them on narrow panes.
                <div
                  ref={pinned}
                  class={cn(
                    '-order-1 border-b border-edge-muted pb-2 @max-[720px]/runs:order-none @max-[720px]/runs:border-b-0 @max-[720px]/runs:pb-0',
                    !selected() && !summaryOpen() && 'mx-auto w-full max-w-3xl'
                  )}
                >
                  {usage().row({
                    // Read lazily, so opening the summary keeps the row (and its focus).
                    get selected() {
                      return summaryOpen();
                    },
                    onSelect: () => usage().onSummaryOpen(true),
                  })}
                </div>
              )}
            </Show>
            <Show
              when={visibleRecords().length}
              fallback={
                <div
                  role="status"
                  class="px-4 py-16 text-center text-sm text-ink-muted"
                >
                  {t('routineRuns.emptyFilter')}
                </div>
              }
            >
              <div
                ref={list}
                role="list"
                aria-label={t('routineRuns.listLabel')}
                class={cn(!selected() && 'mx-auto w-full max-w-3xl')}
                onFocusIn={trackFocus}
              >
                {/* Keyed by date and run, so a new page or run keeps the rows it has. */}
                <For each={dayKeys()}>
                  {(key) => {
                    const day = () => days().find((each) => each.key === key);
                    return (
                      <>
                        <div
                          role="presentation"
                          class="px-2.5 pb-1 pt-3 text-xs font-medium text-ink-muted first:pt-1"
                        >
                          {day()?.label}
                        </div>
                        <For each={day()?.order ?? []}>
                          {(entryKey) => {
                            const entry = () => day()?.entries[entryKey];
                            const run = () => {
                              const current = entry();
                              return current?.kind === 'run'
                                ? current.record
                                : undefined;
                            };
                            const folded = () => {
                              const current = entry();
                              return current?.kind === 'moreSkipped'
                                ? current
                                : undefined;
                            };
                            return (
                              <Switch>
                                <Match when={run()}>
                                  {(record) => (
                                    <RunRow
                                      record={record()}
                                      history={props}
                                      selected={isSelected(record())}
                                      selectedByDefault={
                                        isSelected(record()) && !chosen()
                                      }
                                      onSelect={(newSplit, conversation) =>
                                        choose(record(), newSplit, conversation)
                                      }
                                    />
                                  )}
                                </Match>
                                <Match when={folded()}>
                                  {(fold) => (
                                    <MoreSkippedRow
                                      foldKey={fold().key}
                                      count={fold().listed}
                                      time={
                                        fold().records[0] &&
                                        runTime(fold().records[0])
                                      }
                                      open={fold().open}
                                      onToggle={() =>
                                        toggleSkips(
                                          fold().records,
                                          !fold().open
                                        )
                                      }
                                    />
                                  )}
                                </Match>
                              </Switch>
                            );
                          }}
                        </For>
                      </>
                    );
                  }}
                </For>
              </div>
            </Show>
            <Show when={filtered().length > visibleRecords().length}>
              <Button
                variant="ghost"
                size="sm"
                class={cn('m-1.5 self-start', !selected() && 'self-center')}
                onClick={loadMore}
              >
                {t('routineRuns.loadMore')}
              </Button>
            </Show>
          </Match>
        </Switch>
      </div>
      <Show when={summaryOpen() && props.usage}>
        {(usage) => (
          <div
            ref={(pane) => onElementConnect(pane, () => focusSummary(pane))}
            class="min-h-0 min-w-0 flex-1 overflow-y-auto"
          >
            <Button
              variant="ghost"
              size="sm"
              class="mx-3 mt-3 hidden @max-[720px]/runs:inline-flex"
              onClick={() => {
                usage().onSummaryOpen(false);
                // Back leaves with the summary, so focus returns to the row
                // that opens it.
                pinned?.querySelector('button')?.focus();
              }}
            >
              <CaretLeftIcon class="size-4" />
              {t('routineUsage.back')}
            </Button>
            {usage().summary(heavyRunRow)}
          </div>
        )}
      </Show>
      <Show when={selected()}>
        {(record) => {
          const openItem = () => {
            const run = record().run;
            const item = run && runItem(run.start);
            const open = props.onOpenItem;
            return item && open ? () => open(item, false) : undefined;
          };
          return (
            <div
              class={cn(
                'min-h-0 min-w-0 flex-1 overflow-y-auto',
                !chosen() && '@max-[720px]/runs:hidden'
              )}
            >
              <Button
                variant="ghost"
                size="sm"
                class="mx-3 mt-3 hidden @max-[720px]/runs:inline-flex"
                onClick={() => setState('chosenId', undefined)}
              >
                <CaretLeftIcon class="size-4" />
                {t('routineRuns.back')}
              </Button>
              <RunTitle record={record()} history={props} checkConversation>
                {(title, conversation) => (
                  <RunDetail
                    record={record()}
                    title={title()}
                    planned={props.stepsOf?.(record())}
                    startLine={props.describeStart?.(record())}
                    headerAside={props.usage?.runAside(record())}
                    onOpenItem={openItem()}
                    onOpenRoutine={props.onOpenRoutine}
                    onOpenConversation={openIn(conversation(), false)}
                    onOpenConversationInSplit={
                      props.splits ? openIn(conversation(), true) : undefined
                    }
                  />
                )}
              </RunTitle>
            </div>
          );
        }}
      </Show>
    </div>
  );
}

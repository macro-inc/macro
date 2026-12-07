import { ViewShell, ViewSidebar } from '@app/components/view-shell';
import { formatLocale, t } from '@app/lib/i18n';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import { splitContainerSelector } from '@core/dom-selectors';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import UndoIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Key } from '@solid-primitives/keyed';
import { Button, cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  Match,
  on,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import { ForYouSidebar, listName } from '../components/for-you-sidebar';
import { RefreshSuggestions } from '../components/refresh-suggestions';
import { SectionHeading } from '../components/section-heading';
import { SuggestionRow } from '../components/suggestion-row';
import type {
  RoutinesSource,
  SuggestionItemParts,
} from '../context/suggestions-source';
import {
  type FeedEntry,
  type ForYouList,
  type Priority,
  type RowGroup,
  savedRoutineId,
  waits,
} from '../core/lists';
import type { Suggestion } from '../core/suggestion';
import type { SuggestionsFeed } from '../primitives/feed';
import type { Refresh } from '../primitives/refresh';

/** The page's Refresh control, for the bar above it. */
export function ForYouRefresh(props: { refresh: Refresh }) {
  return (
    <Show when={props.refresh.state()} keyed>
      {(state) => (
        <RefreshSuggestions
          state={state}
          failed={props.refresh.failed()}
          onRefresh={props.refresh.refresh}
        />
      )}
    </Show>
  );
}

function FeedSkeleton() {
  return (
    <Skeleton.Root label={t('suggestions.loading')} class="flex flex-col gap-2">
      <For each={[0, 1, 2, 3, 4]}>
        {() => (
          <div class="flex h-14 items-center gap-3 px-3">
            <Skeleton.Box radius="full" class="mx-0.5 size-6" />
            <div class="flex flex-1 flex-col gap-2">
              <Skeleton.Box radius="full" class="h-3 w-2/5" />
              <Skeleton.Box radius="full" class="h-2.5 w-3/5" />
            </div>
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

/** Nothing in Today waits on the person or is offered by Macro. */
function CaughtUp(props: {
  done: number;
  /** Nothing settled here is held below it, so it fills the page. */
  fill: boolean;
  onSeeDone(): void;
  onBrowseRoutines(): void;
}) {
  return (
    <div
      class={cn(
        'flex flex-col items-center justify-center gap-2 px-4 py-16 text-center',
        props.fill && 'flex-1 pb-32'
      )}
      data-suggestions-caught-up
    >
      <div class="mb-2 flex size-10 items-center justify-center rounded-xl bg-hover text-ink-muted">
        <CheckIcon class="size-5" />
      </div>
      <h2 class="text-lg leading-6 font-semibold">
        {t('suggestions.caughtUpTitle')}
      </h2>
      <p class="max-w-100 text-sm text-ink-muted">
        {props.done > 0
          ? t('suggestions.caughtUpBody', { count: props.done })
          : t('suggestions.caughtUpBodyNone')}
      </p>
      <div class="mt-3 flex items-center gap-2">
        <Button variant="secondary" size="sm" onClick={props.onSeeDone}>
          {t('suggestions.seeDone')}
        </Button>
        <Button variant="ghost" size="sm" onClick={props.onBrowseRoutines}>
          {t('suggestions.browseRoutines')}
        </Button>
      </div>
    </div>
  );
}

/** What an empty list other than Today says. */
function emptyText(list: ForYouList): string {
  return match(list)
    .with('today', () => t('suggestions.caughtUpTitle'))
    .with('toDo', () => t('suggestions.toDoEmpty'))
    .with('suggestions', () => t('suggestions.suggestionsEmpty'))
    .with('done', () => t('suggestions.doneEmpty'))
    .exhaustive();
}

/** What Today calls a priority's section. */
function priorityName(priority: Priority): string {
  return match(priority)
    .with('high', () => t('suggestions.priorityHigh'))
    .with('medium', () => t('suggestions.priorityMedium'))
    .with('low', () => t('suggestions.priorityLow'))
    .exhaustive();
}

/**
 * The For you page: a sidebar of lists (Today, To do, Suggestions, Done)
 * with their counts, links to the person's routines and the topics of
 * Today's rows, and the chosen list's rows under its name and the date.
 * Today's are grouped by priority; a chosen topic's rows are shown alone,
 * under its name. A row that waits opens in place, and the bar's Expand all
 * opens or closes every one shown.
 */
export function ForYouView(props: {
  feed: SuggestionsFeed;
  list: ForYouList;
  onSelectList(list: ForYouList): void;
  /** The key of the topic asked for, shown alone in place of the list. */
  topicKey?: string;
  onSelectTopic(key: string): void;
  routines: RoutinesSource;
  parts: SuggestionItemParts;
  refresh: Refresh;
  focusedId?: string;
  onRetry(): void;
}) {
  const view = () => props.feed.view(props.list);
  // Undefined while the one asked for groups nothing: the list is shown.
  const topic = () =>
    props.feed.topics().find((other) => other.key === props.topicKey);
  const shownTopicKey = createMemo(() => topic()?.key);
  const groups = () => props.feed.groups(props.list, topic());
  const name = () => {
    const shown = topic();
    if (shown) return shown.name;

    // Which topic was asked for isn't known until the feed is.
    return props.topicKey && view().kind === 'loading'
      ? ''
      : listName(props.list);
  };
  // Nothing in Today waits or runs; what settled here may still be held.
  const caughtUp = () =>
    props.list === 'today' &&
    !topic() &&
    (view().kind === 'empty' || props.feed.counts()?.today === 0);
  // A routine Macro proposed since the last visit waits in Suggestions.
  const newIdea = () => {
    const offered = props.feed.view('suggestions');
    return (
      offered.kind === 'rows' &&
      offered.entries.some(
        (entry) =>
          entry.state === 'open' &&
          entry.isNew &&
          entry.suggestion.kind === 'routine'
      )
    );
  };
  // Read where it renders, so it follows the interface language.
  const today = () =>
    new Intl.DateTimeFormat(formatLocale(), {
      weekday: 'long',
      month: 'long',
      day: 'numeric',
    }).format(new Date());

  /** The line under the page's name. */
  const underName = () =>
    caughtUp()
      ? t('suggestions.dateNothingNeeded', { date: today() })
      : today();

  const openRoutines = () => props.routines.openRoutines();

  const markDone = async (suggestion: Suggestion) => {
    const done = await props.feed.markDone(suggestion);
    if (!done) return;

    toast.success(t('suggestions.markedDoneToast'), {
      subtext: suggestion.title,
      dismissStyle: 'icon',
      actions: [
        {
          label: t('suggestions.undo'),
          icon: UndoIcon,
          onClick: () =>
            fireAndForget(props.feed.undoDone(suggestion), 'suggestions'),
        },
      ],
    });
  };

  const accept = async (suggestion: Suggestion) => {
    const taken = await props.feed.accept(suggestion);
    if (!taken || suggestion.kind !== 'routine') return;

    toast.success(t('suggestions.routineOnToast'), {
      subtext: t('suggestions.routineAdded'),
      dismissStyle: 'icon',
      actions: [
        {
          label: t('suggestions.viewRoutine'),
          onClick: () => {
            // The row as the feed now has it, with the routine it saved.
            const listed = props.feed.view('today');
            const saved = (listed.kind === 'rows' ? listed.entries : []).find(
              (other) => other.suggestion.id === suggestion.id
            );
            const routineId = saved && savedRoutineId(saved.suggestion);
            props.routines.openRoutines(routineId);
          },
        },
      ],
    });
  };

  const setRoutineEnabled = (entry: FeedEntry, enabled: boolean) => {
    const routineId = savedRoutineId(entry.suggestion);
    if (!routineId) return;

    fireAndForget(
      props.routines.setEnabled(routineId, enabled),
      'suggestions.routine_enabled'
    );
  };

  // The rows opened in place during this visit, by suggestion id.
  const [expandedIds, setExpandedIds] = createSignal<string[]>([]);
  const setExpanded = (id: string, expanded: boolean) =>
    setExpandedIds((ids) => {
      const others = ids.filter((other) => other !== id);

      return expanded ? [...others, id] : others;
    });
  // The row whose dialog is open, held here for the same reason.
  const [dialogId, setDialogId] = createSignal<string>();
  const setDialogOpen = (id: string, open: boolean) =>
    setDialogId((shown) => {
      if (open) return id;

      return shown === id ? undefined : shown;
    });
  // The rows shown that can open: the ones that wait or run.
  const expandable = () =>
    groups()
      .flatMap((group) => group.entries)
      .filter(waits)
      .map((entry) => entry.suggestion.id);
  const allExpanded = () =>
    expandable().every((id) => expandedIds().includes(id));
  // Only the rows shown: what was opened in another list stays as it was.
  const toggleAll = () => {
    const shown = expandable();
    const open = !allExpanded();
    setExpandedIds((ids) => {
      const others = ids.filter((id) => !shown.includes(id));

      return open ? [...others, ...shown] : others;
    });
  };

  // Rows are kept by suggestion id, so a feed read or a busy flag updates a
  // row in place: focus stays, and the scroll to the one asked for runs once.
  // A row that changes groups is made anew, and doesn't scroll again.
  let scrolledTo: string | undefined;
  createEffect(() => {
    if (props.focusedId !== scrolledTo) scrolledTo = undefined;
  });

  // A link to a suggestion gives its row the keyboard, as a list opened on an
  // item focuses that item, so the arrow keys go on from there. It does once
  // For you's split is active and the row is shown, unless the person put
  // focus inside the split meanwhile; the split itself holding it doesn't
  // count. Focus outside every split (a palette, a menu) waits.
  const panel = useSplitPanel();
  let keyboardAskedFor: string | undefined;
  const giveRowTheKeyboard = () => {
    const id = keyboardAskedFor;
    if (!id || isTouchDevice() || panel?.isPanelActive() === false) return;

    const split = panel?.panelRef();
    const active = document.activeElement;
    const held = active && active !== document.body && active !== split;
    if (held && split?.contains(active)) {
      keyboardAskedFor = undefined;
      return;
    }
    if (held && !active.closest(splitContainerSelector)) return;
    const press = scroller?.querySelector<HTMLElement>(
      `[data-suggestion="${CSS.escape(id)}"] [data-suggestion-press]`
    );
    if (!press?.isConnected) return;

    press.focus({ preventScroll: true });
    if (document.activeElement === press) keyboardAskedFor = undefined;
  };
  createEffect(
    on(
      () => props.focusedId,
      (id) => {
        keyboardAskedFor = id;
        giveRowTheKeyboard();
      }
    )
  );
  createEffect(
    on(() => panel?.isPanelActive(), giveRowTheKeyboard, { defer: true })
  );
  const row = (entry: Accessor<FeedEntry>) => (
    <li
      class="scroll-mt-4"
      ref={(element) => {
        const { id } = untrack(entry).suggestion;
        if (id !== props.focusedId) return;

        onElementConnect(element, () => {
          if (id !== props.focusedId || id === scrolledTo) return;

          scrolledTo = id;
          element.scrollIntoView({ block: 'start' });
          giveRowTheKeyboard();
        });
      }}
    >
      <SuggestionRow
        entry={entry()}
        parts={props.parts}
        routineEnabled={(() => {
          const routineId = savedRoutineId(entry().suggestion);
          return routineId ? props.routines.enabled(routineId) : undefined;
        })()}
        expanded={expandedIds().includes(entry().suggestion.id)}
        onExpandedChange={(expanded) =>
          setExpanded(entry().suggestion.id, expanded)
        }
        dialogOpen={dialogId() === entry().suggestion.id}
        onDialogOpenChange={(open) =>
          setDialogOpen(entry().suggestion.id, open)
        }
        onAccept={(suggestion) =>
          fireAndForget(accept(suggestion), 'suggestions.accept')
        }
        onLook={() =>
          fireAndForget(props.feed.look(entry().suggestion), 'suggestions')
        }
        onOpen={() =>
          fireAndForget(props.feed.open(entry().suggestion), 'suggestions')
        }
        onMarkDone={(suggestion) =>
          fireAndForget(markDone(suggestion), 'suggestions.done')
        }
        onUndoDone={() =>
          fireAndForget(props.feed.undoDone(entry().suggestion), 'suggestions')
        }
        onStop={() =>
          fireAndForget(props.feed.stop(entry().suggestion), 'suggestions')
        }
        onDismiss={() =>
          fireAndForget(props.feed.dismiss(entry().suggestion), 'suggestions')
        }
        onUndoDismiss={() =>
          fireAndForget(
            props.feed.undoDismiss(entry().suggestion),
            'suggestions'
          )
        }
        onRoutineEnabled={(enabled) => setRoutineEnabled(entry(), enabled)}
        onOpenAbout={props.feed.openAbout}
      />
    </li>
  );

  // A priority has its name over its rows, with how many of them wait; a
  // list's or a topic's rows, in one group, have no heading.
  const heading = (group: RowGroup) =>
    group.priority ? priorityName(group.priority) : undefined;
  const rowsOf = (group: Accessor<RowGroup>) => {
    const headingId = createUniqueId();
    return (
      <div
        class={cn(heading(group()) && 'pt-4')}
        role={heading(group()) ? 'group' : undefined}
        aria-labelledby={heading(group()) ? headingId : undefined}
        data-suggestion-group={group().priority ?? ''}
      >
        <Show when={heading(group())}>
          {(name) => (
            <SectionHeading
              id={headingId}
              name={name()}
              waiting={group().entries.filter(waits).length}
            />
          )}
        </Show>
        <ul class="m-0 flex list-none flex-col gap-2 p-0">
          <Key each={group().entries} by={(entry) => entry.suggestion.id}>
            {row}
          </Key>
        </ul>
      </div>
    );
  };

  let scroller: HTMLElement | undefined;
  // Each list and topic starts at its top: they share one scroller, and what
  // is shown can change from the sidebar or from history (Back). A feed read
  // that leaves the same one shown moves nothing, and a link to one suggestion
  // scrolls to it instead.
  createEffect(
    on(
      [() => props.list, shownTopicKey],
      () => {
        if (!props.focusedId) scroller?.scrollTo({ top: 0 });
      },
      { defer: true }
    )
  );
  // A link to a suggestion whose row is already on screen (For you open in
  // another split) makes no new row to scroll itself there, so scroll here.
  createEffect(
    on(
      () => props.focusedId,
      (id) => {
        if (!id || id === scrolledTo) return;

        const shown = scroller
          ?.querySelector(`[data-suggestion="${CSS.escape(id)}"]`)
          ?.closest('li');
        if (!shown) return;

        scrolledTo = id;
        shown.scrollIntoView({ block: 'start' });
        giveRowTheKeyboard();
      },
      { defer: true }
    )
  );
  const selectList = (list: ForYouList) => {
    // Choosing the list already shown changes nothing the effect above
    // follows, but still starts it at its top.
    if (list === props.list) scroller?.scrollTo({ top: 0 });
    props.onSelectList(list);
  };
  const selectTopic = (key: string) => {
    if (key === topic()?.key) scroller?.scrollTo({ top: 0 });
    props.onSelectTopic(key);
  };

  return (
    <ViewShell.Root
      asidePreferenceKey="for-you"
      resizable
      aside={{ preserveDuringResize: false }}
      main={{ preferredWidth: 720 }}
    >
      <ViewShell.Aside>
        <ForYouSidebar
          list={topic() ? undefined : props.list}
          counts={props.feed.counts()}
          onSelect={selectList}
          ideas={props.routines.ideas()}
          newIdea={newIdea()}
          routines={props.routines.routines()}
          onOpenRoutines={openRoutines}
          topics={props.feed.topics()}
          topic={topic()?.key}
          onSelectTopic={selectTopic}
        />
      </ViewShell.Aside>
      <ViewShell.Main>
        <ViewShell.TopBar>
          <ViewSidebar.Title caret={false}>{name()}</ViewSidebar.Title>
          <div class="ml-auto flex items-center gap-2">
            <Show when={expandable().length > 0}>
              <Button
                variant="ghost"
                size="sm"
                onClick={toggleAll}
                data-suggestions-expand-all
              >
                {allExpanded()
                  ? t('suggestions.collapseAll')
                  : t('suggestions.expandAll')}
              </Button>
            </Show>
            <ForYouRefresh refresh={props.refresh} />
          </div>
        </ViewShell.TopBar>
        <section
          ref={scroller}
          class="min-h-0 flex-1 overflow-y-auto px-8"
          aria-label={name()}
        >
          <div class="mx-auto flex min-h-full w-full max-w-180 flex-col gap-6 pt-9 pb-16">
            <header class="flex flex-col gap-0.5 px-4">
              <h1 class="min-h-10 text-[34px] leading-10 font-bold tracking-tight">
                {name()}
              </h1>
              <Show when={underName()}>
                {(line) => (
                  <p class="text-base text-ink-muted" data-suggestions-date>
                    {line()}
                  </p>
                )}
              </Show>
            </header>
            <Switch>
              <Match when={view().kind === 'loading'}>
                <FeedSkeleton />
              </Match>
              <Match when={view().kind === 'error'}>
                <div
                  role="alert"
                  class="flex items-center justify-between gap-4 px-4 py-5 text-sm text-ink-muted"
                >
                  <span>{t('suggestions.loadError')}</span>
                  <Button variant="ghost" size="sm" onClick={props.onRetry}>
                    {t('suggestions.retry')}
                  </Button>
                </div>
              </Match>
              <Match when={true}>
                <Show when={caughtUp()}>
                  <CaughtUp
                    done={props.feed.counts()?.done ?? 0}
                    fill={groups().length === 0}
                    onSeeDone={() => selectList('done')}
                    onBrowseRoutines={openRoutines}
                  />
                </Show>
                <Show when={view().kind === 'empty' && props.list !== 'today'}>
                  <p
                    class="px-4 py-5 text-sm text-ink-muted"
                    data-suggestions-empty
                  >
                    {emptyText(props.list)}
                  </p>
                </Show>
                <Key
                  each={groups()}
                  by={(group) => group.priority ?? topic()?.key ?? ''}
                >
                  {rowsOf}
                </Key>
              </Match>
            </Switch>
          </div>
        </section>
      </ViewShell.Main>
    </ViewShell.Root>
  );
}

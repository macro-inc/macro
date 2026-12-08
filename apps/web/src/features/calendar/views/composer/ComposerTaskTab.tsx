import { formatLocale, t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import ClockIcon from '@icon/system/regular/clock.svg';
import {
  Button,
  CommandMenuEmptyState,
  createCommandListController,
  TextField,
} from '@ui';
import {
  createSignal,
  createUniqueId,
  type JSX,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
} from 'solid-js';
import {
  ComposerFieldRow,
  composerFieldButtonClasses,
} from '../../components/composer/parts/ComposerFieldRow';
import { ComposerKind } from '../../components/composer/parts/ComposerKind';
import { ComposerRow } from '../../components/composer/rows/ComposerRow';
import { ComposerTaskResults } from '../../components/composer/task-tab/ComposerTaskResults';
import { useCalendarComposer } from '../../context/calendar-composer-context';
import { useComposerTaskTab } from '../../context/composer-task-tab-context';
import { taskDueLabel } from '../../core/calendar-task';
import { whenSummary } from '../../core/when-summary';
import {
  type ComposerTask,
  useComposerTaskSearch,
} from '../../hooks/use-composer-task-search';
import { withComposerTimeZone } from '../../primitives/composer-time-zone';

type PlannedSlot = { start: Date; end: Date };

/** Plans a slot of time on a task, and says why a slot can't be planned. */
export type PlanTaskSlot = {
  /** Resolves to why the plan failed, if it did. */
  plan: (taskId: string, slot: PlannedSlot) => Promise<string | undefined>;
  /** Why the slot can't be planned before it is sent, if it can't. */
  refusal: (slot: PlannedSlot) => string | undefined;
};

/**
 * The slot popover's Task tab: a search where the title was, my open tasks
 * first, the slot's time, and Plan. It plans the selected task on the slot;
 * Enter in the search does the same.
 */
export function ComposerTaskTab(props: {
  query: string;
  onQueryChange: (query: string) => void;
  plan: PlanTaskSlot;
  onCancel: () => void;
  onPlanned: () => void;
}): JSX.Element {
  const model = useCalendarComposer();
  const id = createUniqueId();
  const search = useComposerTaskSearch(() => props.query);
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal<string>();
  const taskTab = useComposerTaskTab();
  let field: HTMLTextAreaElement | undefined;
  // The tab mounts in place of the event fields, after the page handled its
  // autofocus, so the search takes focus itself.
  onMount(() => {
    if (!taskTab?.choicesKeepFocus()) field?.focus({ preventScroll: true });
  });
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const slot = (): PlannedSlot | undefined => {
    const time = model.controller.eventTime();
    if (!time || time.kind !== 'timed') return undefined;
    const zoned = withComposerTimeZone(time, model.state(), model.timeZone());
    if (!zoned || zoned.kind !== 'timed') return undefined;
    return { start: new Date(zoned.startsAt), end: new Date(zoned.endsAt) };
  };
  const refusal = () => {
    const planned = slot();
    return planned ? props.plan.refusal(planned) : undefined;
  };
  const plan = async (task: ComposerTask) => {
    const planned = slot();
    if (!planned || pending() || refusal()) return;
    setPending(true);
    setError(undefined);
    const failure = await props.plan.plan(task.id, planned);
    // Closed while the plan was out: the popover has moved on.
    if (disposed) return;
    setPending(false);
    if (failure) {
      setError(failure);
      field?.focus({ preventScroll: true });
      return;
    }
    props.onPlanned();
  };
  const list = createCommandListController({
    items: search.results,
    onSelect: (task) => fireAndForget(plan(task), 'calendar.task.plan'),
  });
  const selected = () => search.results()[list.selectedIndex()];
  const dueLabel = (due: Date) => taskDueLabel(due, new Date(), formatLocale());
  const slotLabel = () =>
    whenSummary(
      model.state().start,
      model.state().end,
      false,
      model.range.timeFormat ?? '12-hour',
      formatLocale(),
      ', '
    );

  return (
    <>
      <div class="flex min-h-0 flex-1 flex-col gap-2 px-6 pt-1 pb-3">
        <div class="flex flex-col gap-1">
          <ComposerRow heading inset>
            <TextField
              class="min-w-0 w-full"
              value={props.query}
              onChange={(value) => {
                props.onQueryChange(value);
                list.setSelectedIndex(0);
              }}
              // Read-only, not disabled: Enter here keeps the keyboard here
              // while the plan is out.
              readOnly={pending()}
            >
              <TextField.TextArea
                ref={field}
                variant="title"
                class="rounded-md"
                rows={1}
                autoResize
                role="combobox"
                aria-expanded="true"
                aria-controls={`${id}-tasks`}
                aria-activedescendant={
                  selected() ? `${id}-tasks-${list.selectedIndex()}` : undefined
                }
                aria-label={t('calendar.searchTasksToPlan')}
                placeholder={t('calendar.searchTasksToPlan')}
                onKeyDown={(event: KeyboardEvent) => {
                  if (event.isComposing) return;
                  if (event.key === 'ArrowDown') {
                    event.preventDefault();
                    list.selectNext();
                  }
                  if (event.key === 'ArrowUp') {
                    event.preventDefault();
                    list.selectPrevious();
                  }
                  if (event.key === 'Enter') {
                    event.preventDefault();
                    list.selectSelected();
                  }
                }}
              />
            </TextField>
          </ComposerRow>
          <ComposerRow inset class="pt-1">
            <ComposerKind f3 disabled={pending()} />
          </ComposerRow>
        </div>
        <div
          class="flex min-h-0 flex-1 flex-col pl-6"
          aria-label={t('calendar.tasksToPlan')}
        >
          <ComposerTaskResults
            id={`${id}-tasks`}
            tasks={search.results()}
            selectedIndex={list.selectedIndex()}
            scrollSelectedIntoView={list.shouldScrollSelectedIntoView()}
            dueLabel={dueLabel}
            disabled={pending()}
            onSelect={(task) => fireAndForget(plan(task), 'calendar.task.plan')}
            onPointerSelect={list.setSelectedIndexFromPointer}
          />
          <Show when={!search.loading() && search.results().length === 0}>
            <Switch
              fallback={
                <CommandMenuEmptyState>
                  {props.query.trim()
                    ? t('calendar.noTasksMatch')
                    : t('calendar.noOpenTasks')}
                </CommandMenuEmptyState>
              }
            >
              <Match when={search.failed()}>
                <Button
                  variant="ghost"
                  size="xs"
                  class="self-start"
                  onClick={() =>
                    fireAndForget(search.retry(), 'calendar.composer.tasks')
                  }
                >
                  {t('calendar.retryTasks')}
                </Button>
              </Match>
            </Switch>
          </Show>
        </div>
        <ComposerFieldRow size="md" icon={<ClockIcon class="size-4.5" />}>
          <span class="flex min-h-8 items-center pl-3 text-sm">
            {slotLabel()}
          </span>
        </ComposerFieldRow>
        <Show when={refusal()}>
          {(reason) => (
            <ComposerRow inset>
              <p class="text-sm text-ink-muted">{reason()}</p>
            </ComposerRow>
          )}
        </Show>
        <Show when={error()}>
          {(message) => (
            <ComposerRow inset>
              <p role="alert" class="text-sm text-failure">
                {message()}
              </p>
            </ComposerRow>
          )}
        </Show>
      </div>
      <div class="flex shrink-0 items-center gap-2 border-t border-divider py-4 pr-4 pl-2">
        <div class="flex-1" />
        <div class="flex items-center gap-1">
          <Button
            variant="ghost"
            size="md"
            class={composerFieldButtonClasses()}
            disabled={pending()}
            onClick={props.onCancel}
          >
            {t('common.cancel')}
          </Button>
          <Button
            variant="primary"
            size="md"
            class={composerFieldButtonClasses()}
            disabled={pending() || !selected() || !slot() || !!refusal()}
            onClick={() => {
              const task = selected();
              if (task) fireAndForget(plan(task), 'calendar.task.plan');
            }}
          >
            {t('calendar.planTask')}
          </Button>
        </div>
      </div>
    </>
  );
}

import { formatLocale, t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import ClockIcon from '@icon/system/regular/clock.svg';
import {
  Button,
  CommandMenuEmptyState,
  createCommandListController,
  TextField,
} from '@ui';
import { createSignal, createUniqueId, type JSX, Show } from 'solid-js';
import { ComposerFieldRow } from '../../components/composer/parts/ComposerFieldRow';
import { ComposerKind } from '../../components/composer/parts/ComposerKind';
import { ComposerTaskResults } from '../../components/composer/task-tab/ComposerTaskResults';
import { useCalendarComposer } from '../../context/calendar-composer-context';
import { taskDueLabel } from '../../core/calendar-task';
import { whenSummary } from '../../core/when-summary';
import {
  type ComposerTask,
  useComposerTaskSearch,
} from '../../hooks/use-composer-task-search';
import { withComposerTimeZone } from '../../primitives/composer-time-zone';

export type PlannedSlot = { start: Date; end: Date };

/** Plans a slot of time on a task; resolves to why it failed, if it did. */
export type PlanTaskSlot = (
  task: { id: string; title: string },
  slot: PlannedSlot
) => Promise<{ ok: true } | { ok: false; message: string }>;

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
  const slot = (): PlannedSlot | undefined => {
    const time = model.controller.eventTime();
    if (!time || time.kind !== 'timed') return undefined;
    const zoned = withComposerTimeZone(time, model.state(), model.timeZone());
    if (!zoned || zoned.kind !== 'timed') return undefined;
    return { start: new Date(zoned.startsAt), end: new Date(zoned.endsAt) };
  };
  const plan = async (task: ComposerTask) => {
    const planned = slot();
    if (!planned || pending()) return;
    setPending(true);
    setError(undefined);
    const result = await props.plan(task, planned);
    setPending(false);
    if (!result.ok) {
      setError(result.message);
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
      <div class="flex min-h-0 flex-1 flex-col gap-2.5 px-6 pt-1 pb-3">
        <div class="flex flex-col gap-1">
          <div class="pl-8 pt-0.5">
            <TextField
              class="min-w-0 w-full"
              value={props.query}
              onChange={(value) => {
                props.onQueryChange(value);
                list.setSelectedIndex(0);
              }}
              disabled={pending()}
            >
              <TextField.TextArea
                variant="title"
                class="rounded-md"
                rows={1}
                autoResize
                autofocus
                role="combobox"
                aria-expanded="true"
                aria-controls={`${id}-tasks`}
                aria-activedescendant={
                  selected() ? `${id}-tasks-${list.selectedIndex()}` : undefined
                }
                aria-label={t('calendar.searchTasksToPlan')}
                placeholder={t('calendar.searchTasksToPlan')}
                onKeyDown={(event: KeyboardEvent) => {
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
          </div>
          <div class="pl-8 pt-1">
            <ComposerKind f3 />
          </div>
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
            <CommandMenuEmptyState>
              {props.query.trim()
                ? t('calendar.noTasksMatch')
                : t('calendar.noOpenTasks')}
            </CommandMenuEmptyState>
          </Show>
        </div>
        <ComposerFieldRow size="md" icon={<ClockIcon class="size-4.5" />}>
          <span class="flex min-h-8 items-center pl-3 text-sm">
            {slotLabel()}
          </span>
        </ComposerFieldRow>
        <Show when={error()}>
          {(message) => (
            <p role="alert" class="pl-8 text-sm text-failure">
              {message()}
            </p>
          )}
        </Show>
      </div>
      <div class="flex shrink-0 items-center gap-2 border-t border-divider py-4 pr-4 pl-2">
        <div class="flex-1" />
        <div class="flex items-center gap-1">
          <Button
            variant="ghost"
            size="field"
            disabled={pending()}
            onClick={props.onCancel}
          >
            {t('common.cancel')}
          </Button>
          <Button
            variant="primary"
            size="field"
            disabled={pending() || !selected() || !slot()}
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

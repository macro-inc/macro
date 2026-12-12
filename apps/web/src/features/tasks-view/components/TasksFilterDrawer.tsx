import type { ListControlOption } from '@app/components/view-shell/ListDropdowns';
import { MobileFilterDrawer } from '@app/components/view-shell/MobileFilterDrawer';
import { t } from '@app/lib/i18n';
import { shownPage } from '@components/app/mobile/close-on-navigation';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { fireAndForget } from '@core/util/fireAndForget';
import { useSelectedFirst } from '@core/util/useSelectedFirst';
import { Accordion } from '@kobalte/core/accordion';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { Key } from '@solid-primitives/keyed';
import { type DialogHandle, Input } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  getOwner,
  onCleanup,
  Show,
} from 'solid-js';
import { taskGroupOptions, taskSortOptions } from '../constants';
import { useTaskFilters } from '../filters/use-task-filters';
import { useTasksView } from '../tasks-view-context';
import {
  TaskSavedViewActions,
  TaskSavedViewCreateBanner,
} from '../views/task-saved-views';
import { TaskDueDateRangeDialog } from './task-due-date-range-dialog';

type SavedViewScope = ReturnType<
  ReturnType<typeof useTasksView>['savedViewScope']
>;

type PendingSavedViewAction = {
  create: () => DialogHandle | undefined;
  scope: SavedViewScope;
};

export function TasksFilterDrawer(props: { inline?: boolean }) {
  const startDates = useStartDateEnabled();
  const {
    state,
    setPrimarySort,
    setState,
    savedViews,
    savedViewScope,
    columns,
  } = useTasksView();
  const filters = useTaskFilters();
  const [open, setDrawerOpen] = createSignal(false);
  const [assigneeSearch, setAssigneeSearch] = createSignal('');
  const [expandedSections, setExpandedSections] = createSignal<string[]>([
    filters.groups()[0]?.id ?? 'status',
  ]);
  const setOpen = (value: boolean) => {
    filters
      .groups()
      .find((group) => group.id === 'assignees')
      ?.onOpenChange?.(value);
    if (!value) {
      setAssigneeSearch('');
    }
    setDrawerOpen(value);
  };
  const owner = getOwner();
  let disposed = false;
  let pending: PendingSavedViewAction | undefined;
  onCleanup(() => {
    disposed = true;
    pending = undefined;
  });
  const onCreate = (create: () => DialogHandle | undefined) => {
    pending = { create, scope: savedViewScope() };
    setOpen(false);
  };
  const reopen = async (dialog: DialogHandle, scope: SavedViewScope) => {
    // A navigation that closed the dialog took the user elsewhere.
    const page = shownPage();
    await dialog.closed;
    if (disposed || scope !== savedViewScope() || page !== shownPage()) return;
    setOpen(true);
  };
  const afterClose = (present: boolean) => {
    if (present || open()) return;
    const action = pending;
    pending = undefined;
    if (!action) return;
    queueMicrotask(() =>
      queueMicrotask(() => {
        if (disposed || open() || action.scope !== savedViewScope()) return;
        const dialog = action.create();
        if (dialog) fireAndForget(reopen(dialog, action.scope), 'saved-views');
        else setOpen(true);
      })
    );
  };
  const primarySort = () => state.sort[0]?.id ?? 'updated_at';
  const editingSavedView = () => {
    const view = savedViews?.view();
    return view?.kind === 'saved' && view.dirty;
  };

  return (
    <>
      <MobileFilterDrawer
        open={open()}
        onOpenChange={setOpen}
        onContentPresentChange={afterClose}
        triggerLabel={t('tasksView.openFilters')}
        triggerIcon={columns.flag() ? 'filter' : 'controls'}
        inline={props.inline}
        label={t('tasksView.listControls')}
        activeCount={filters.activeCount()}
        onClear={filters.clear}
        contentOverlay={() => (
          <TaskSavedViewCreateBanner dialogOwner={owner} onCreate={onCreate} />
        )}
        footerEnd={() =>
          editingSavedView() && (
            <TaskSavedViewActions dialogOwner={owner} onCreate={onCreate} />
          )
        }
      >
        {/* With `enable-task-columns` the Display menu beside this drawer has Sort and Group. */}
        <Show when={!columns.flag() && !state.search.trim()}>
          <MobileDrawer.Label id="task-sort-label" class="pt-4">
            {t('viewMenus.sort')}
          </MobileDrawer.Label>
          <MobileDrawer.Section
            role="radiogroup"
            aria-labelledby="task-sort-label"
          >
            <For each={taskSortOptions(startDates())}>
              {(option) => {
                const selected = () => primarySort() === option.id;

                return (
                  <MobileFilterDrawer.Option
                    selectionMode="single"
                    checked={selected()}
                    onChange={() => setPrimarySort(option.id)}
                  >
                    {option.label}
                  </MobileFilterDrawer.Option>
                );
              }}
            </For>
          </MobileDrawer.Section>
        </Show>

        <Show when={!columns.flag()}>
          <MobileDrawer.Label id="task-group-label" class="pt-4">
            {t('viewMenus.group')}
          </MobileDrawer.Label>
          <MobileDrawer.Section
            role="radiogroup"
            aria-labelledby="task-group-label"
          >
            <For each={taskGroupOptions(startDates())}>
              {(option) => {
                const selected = () => state.groupBy === option.id;

                return (
                  <MobileFilterDrawer.Option
                    selectionMode="single"
                    checked={selected()}
                    onChange={() => setState('groupBy', option.id)}
                  >
                    {option.label}
                  </MobileFilterDrawer.Option>
                );
              }}
            </For>
          </MobileDrawer.Section>
        </Show>

        <MobileDrawer.Label class="pt-4">
          {t('viewMenus.filters')}
        </MobileDrawer.Label>
        <Accordion
          multiple
          collapsible
          value={expandedSections()}
          onChange={(value) => {
            const wasOpen = expandedSections().includes('assignees');
            const isOpen = value.includes('assignees');
            if (wasOpen !== isOpen) {
              filters
                .groups()
                .find((group) => group.id === 'assignees')
                ?.onOpenChange?.(isOpen);
              if (!isOpen) setAssigneeSearch('');
            }
            setExpandedSections(value);
          }}
        >
          <div class="flex flex-col gap-3">
            <Key each={filters.groups()} by="id">
              {(group) => {
                const activeCount = createMemo(() => {
                  if (group().id === 'assignees' || group().createSource)
                    return filters.selectedIds(group().id).length;
                  return group().options.filter(
                    (option) =>
                      option.id !== group().defaultOptionId &&
                      filters.isSelected(group().id, option.id)
                  ).length;
                });
                const visibleOptions = () => {
                  const options = group().options;
                  if (group().id !== 'assignees') return options;

                  const search = assigneeSearch().toLowerCase();
                  if (!search) return options;

                  return options.filter((option) =>
                    option.label.toLowerCase().includes(search)
                  );
                };
                let orderedOptions = visibleOptions;
                if (group().id === 'assignees') {
                  orderedOptions = useSelectedFirst({
                    items: visibleOptions,
                    selectedIds: filters.selectedAssigneesAtViewEntry,
                    searchQuery: assigneeSearch,
                    getId: (option) => option.id,
                    sortDeps: [filters.selectedAssigneesAtViewEntry],
                  });
                }
                const renderOptions = (
                  options: Accessor<ListControlOption<string>[]>
                ) => (
                  <>
                    <For each={options()}>
                      {(option) => (
                        <MobileFilterDrawer.Option
                          selectionMode={group().selectionMode ?? 'multiple'}
                          checked={filters.isSelected(group().id, option.id)}
                          onChange={(checked) =>
                            filters.setSelected(group().id, option.id, checked)
                          }
                          icon={option.icon?.()}
                        >
                          {option.content?.() ?? option.label}
                        </MobileFilterDrawer.Option>
                      )}
                    </For>
                    {group().footer}
                  </>
                );

                return (
                  <MobileFilterDrawer.Section
                    value={group().id}
                    label={group().label}
                    activeCount={activeCount()}
                  >
                    <Show
                      when={group().createSource}
                      fallback={
                        <>
                          <Show when={group().id === 'assignees'}>
                            <div class="flex items-center gap-2 px-3 pb-2">
                              <Input
                                class="min-w-0 flex-1"
                                aria-label={group().searchPlaceholder}
                                placeholder={group().searchPlaceholder}
                                value={assigneeSearch()}
                                onInput={(event) =>
                                  setAssigneeSearch(event.currentTarget.value)
                                }
                              />
                            </div>
                          </Show>
                          {renderOptions(orderedOptions)}
                        </>
                      }
                    >
                      {(createSource) => (
                        <MobileFilterDrawer.SourceOptions
                          groupId={group().id}
                          createSource={createSource()}
                          activeIds={() => filters.selectedIds(group().id)}
                          enabled={() =>
                            open() && expandedSections().includes(group().id)
                          }
                          placeholder={group().searchPlaceholder}
                          onChange={(id, checked) =>
                            filters.setSelected(group().id, id, checked)
                          }
                        />
                      )}
                    </Show>
                  </MobileFilterDrawer.Section>
                );
              }}
            </Key>
          </div>
        </Accordion>
      </MobileFilterDrawer>
      <TaskDueDateRangeDialog
        value={filters.customRange()}
        onChange={filters.setCustomRange}
        onApply={filters.applyCustomRange}
      />
    </>
  );
}

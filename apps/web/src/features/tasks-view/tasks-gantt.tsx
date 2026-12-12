import { Gantt } from '@app/components/gantt/gantt';
import { ganttGroupPlacement } from '@app/components/gantt/gantt-group-placement';
import {
  resolveEntityActionViewContext,
  toSingleEntityActionListState,
} from '@app/features/next-soup/actions';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { SoupEntityContextMenu } from '@app/features/soup';
import { t } from '@app/lib/i18n';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { getTaskStatus, type TaskEntityWithProperties } from '@entity';
import { markRowNotificationsSeenOnOpen } from '@notifications/mark-row-seen';
import { usePropertyEntityDisplay } from '@property/hooks/usePropertyEntityDisplay';
import { usePropertyUserDisplay } from '@property/hooks/usePropertyUserDisplay';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { isClosedStatus } from '@property/utils/task-status';
import { type Accessor, type JSX, Show } from 'solid-js';
import { TASK_SORT_DEFINITIONS } from './constants';
import {
  taskGanttDates,
  taskGanttTimed,
  taskGanttWholeDayEnd,
} from './queries/task-gantt';
import { createTaskGanttQueries } from './queries/task-gantt-queries';
import { useTasksView } from './tasks-view-context';
import type { TaskCreateOptions } from './types';
import { TaskGanttView } from './views/task-gantt-view';

/** Reuses the host's filtered task source and task-opening capability. */
export function TasksGantt(props: { ref?: (element: HTMLDivElement) => void }) {
  const context = useTasksView();
  const { source, state, setState, openTask } = context;
  const panel = useSplitPanelOrThrow();
  const notificationSource = useGlobalNotificationSource();
  const layout = useSplitLayout();
  const createTask = (options?: TaskCreateOptions) =>
    layout.popoverSplit({
      type: 'component',
      id: 'task-compose',
      params: {
        initialDueDate: options?.dueDate,
        composerContext: options?.composerContext,
      },
    });
  const onCreate = () =>
    context.createTask ?? (!context.scopeKey ? createTask : undefined);
  const startDates = useStartDateEnabled();
  const queries = createTaskGanttQueries({
    rows: source.boardRows ?? source.items,
    grouping: () => state.groupBy,
  });
  const viewContext = () =>
    resolveEntityActionViewContext({
      activeListView: panel.handle.content().id,
      activeTab: state.tab,
    });
  const onOpen = (task: TaskEntityWithProperties, event: MouseEvent) => {
    const opened = openTask(
      { id: task.id, fallbackName: task.name },
      { event }
    );

    if (opened) return;
    markRowNotificationsSeenOnOpen(task, notificationSource);

    fireAndForget(
      openEntityInSplitFromUnifiedList(task, {
        splitHandle: panel.handle,
        referredFrom: 'tasks',
        openInNewSplit:
          event.shiftKey || event.metaKey || event.ctrlKey || event.altKey,
      }),
      'open-entity-in-split'
    );
  };
  const renderEntity = (
    task: Accessor<TaskEntityWithProperties>,
    label: JSX.Element
  ) => {
    const list = toSingleEntityActionListState(task);
    const deadlineWarning = () => {
      const entity = task();
      const status = getTaskStatus(entity);
      return (
        !(entity.subType?.type === 'task' && entity.subType.is_completed) &&
        !isClosedStatus(status)
      );
    };
    return (
      <SoupEntityContextMenu
        as="div"
        entity={task()}
        list={list}
        selectedEntities={() => []}
        viewContext={viewContext()}
      >
        {label}
        <Gantt.Bar
          {...taskGanttDates(task(), startDates())}
          timed={startDates() && taskGanttTimed(task())}
          wholeDay={startDates() ? taskGanttWholeDayEnd(task()) : undefined}
          regroup={startDates()}
          onReschedule={
            startDates() && queries.canReschedule(task().id)
              ? (range) => queries.reschedule(task().id, range)
              : undefined
          }
          title={task().name}
          deadlineWarning={deadlineWarning()}
          onClick={(event) => onOpen(task(), event)}
        >
          <Show when={getTaskStatus(task())}>
            {(status) => (
              <TaskStatusIcon
                decorative
                status={status()}
                class="size-3.5 shrink-0"
              />
            )}
          </Show>
          <Gantt.BarTitle>{task().name}</Gantt.BarTitle>
        </Gantt.Bar>
      </SoupEntityContextMenu>
    );
  };

  return (
    <TaskGanttView
      ref={props.ref}
      startDates={startDates()}
      source={source}
      groupBy={state.groupBy}
      groupMoves={{
        scope: JSON.stringify([
          context.scopeKey,
          state.tab,
          state.groupBy,
          state.search,
          state.facets,
        ]),
        canDrag: queries.canDrag,
        canDrop: queries.canMove,
        getPlacement: (move) =>
          ganttGroupPlacement({
            items: source.items(),
            move,
            getEntity: (row) =>
              row.kind === 'entity' ? row.entity : undefined,
            getGroup: (row) =>
              row.kind === 'section-header' ? undefined : row.groupId,
            compare: (left, right) => {
              for (const selection of state.sort) {
                const definition = TASK_SORT_DEFINITIONS.find(
                  (value) => value.id === selection.id
                );
                const result =
                  (definition?.compare(left, right) ?? 0) *
                  (selection.reversed ? -1 : 1);
                if (result) return result;
              }
              return 0;
            },
          }),
        onMove: async (move) => {
          await queries.moveGroup(move);
          try {
            await source.refresh?.();
          } catch {
            toast.failure(t('tasksView.timelineRefreshFailed'));
          }
        },
      }}
      createAssigneeName={(id) => usePropertyUserDisplay(id).name}
      createProjectName={(id) =>
        usePropertyEntityDisplay(id, () => 'INITIATIVE').name
      }
      isGroupExpanded={(id) => !state.collapsedGroupIds.includes(id)}
      onToggleGroup={(id) =>
        setState('collapsedGroupIds', (ids) =>
          ids.includes(id)
            ? ids.filter((current) => current !== id)
            : [...ids, id]
        )
      }
      onCreate={onCreate() && ((dates) => onCreate()?.({ dueDate: dates.end }))}
      onOpen={onOpen}
      renderEntity={renderEntity}
    />
  );
}

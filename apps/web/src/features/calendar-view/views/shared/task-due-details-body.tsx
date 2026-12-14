import type { CalendarTaskSurface } from '@app/features/calendar/hooks/use-calendar-task-actions';
import { useCalendarTaskActions } from '@app/features/calendar/hooks/use-calendar-task-actions';
import type { CalendarTaskSelection } from '@app/features/calendar/hooks/use-calendar-task-flags';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import {
  calendarTaskOf,
  calendarTaskRemovable,
  calendarTaskUrgency,
} from '@app/features/calendar/utils/calendar-task-entity';
import { createDateBucketBoundariesSignal } from '@app/features/tasks-view/primitives/create-date-bucket-boundaries';
import { openPlanTime } from '@app/features/time-tracking/plan-time';
import { createReportTaskQuery } from '@app/features/time-tracking/queries/report-task';
import { TaskEditAccess } from '@app/features/time-tracking/report-host';
import { useUserId } from '@core/context/user';
import { getTaskAssigneeIds } from '@entity/utils/task-properties';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { mapGraphqlProperties } from '@queries/soup/graphql/record-fields';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { Skeleton } from '@ui';
import { createMemo, Suspense, untrack } from 'solid-js';
import { useCalendarTaskMembership } from './sidebar-tasks-context';
import { TaskDueCard } from './task-due-card';

export interface TaskDueDetailsProps {
  selection: CalendarTaskSelection;
  task: CalendarTaskItem;
  surface: CalendarTaskSurface;
  overdue: boolean;
  onClose: () => void;
}

/** Access is resolved only for the one card being shown, never for every flag. */
export function TaskDueDetailsBody(props: TaskDueDetailsProps) {
  const taskId = props.task.id;
  const read = createReportTaskQuery(() => taskId, getGraphqlSoupClient);
  const task = createMemo(
    (last: CalendarTaskItem) => {
      const current = read();
      return current
        ? calendarTaskOf({
            ...last.entity,
            name: current.name,
            properties: mapGraphqlProperties(current.properties),
            subType: {
              type: 'task',
              is_completed:
                current.subType?.__typename === 'GraphqlTaskSubType' &&
                current.subType.isCompleted,
            },
          })
        : last;
    },
    untrack(() => props.task)
  );
  const calendar = createDateBucketBoundariesSignal();
  const overdue = () =>
    calendarTaskUrgency(task(), calendar(), Date.now()) === 'danger';
  const userId = useUserId();
  const actions = useCalendarTaskActions();
  const sessionsEnabled = useCalendarSessionsFlag();
  const save = useBulkSaveEntityPropertiesMutation();
  const own = () => getTaskAssigneeIds(task().entity).includes(userId() ?? '');
  const membership = useCalendarTaskMembership();
  const canRemove = () =>
    membership !== undefined &&
    calendarTaskRemovable(task(), {
      added: membership.preferences.ids().includes(taskId),
      planned: membership.planning()?.isPlanned(taskId) ?? false,
      viewerId: userId(),
    });
  return (
    <Suspense fallback={<Skeleton.Line class="h-48 w-80" />}>
      <TaskEditAccess taskId={props.task.id}>
        {(access) => {
          const canEdit = () => own() && access() === true;
          return (
            <TaskDueCard
              task={task()}
              canEdit={canEdit()}
              canComplete={canEdit() && actions.canComplete(task())}
              canPlan={canEdit() && sessionsEnabled()}
              canRemove={canRemove()}
              overdue={overdue()}
              onSave={(property, apiValues) => {
                if (!canEdit() || task().completed)
                  return Promise.reject(new Error('Task is not editable'));
                return save.mutateAsync({
                  properties: [
                    {
                      entityId: taskId,
                      entityType: 'TASK',
                      property,
                      apiValues,
                    },
                  ],
                });
              }}
              onOpen={() => {
                actions.open(task(), props.surface);
                props.onClose();
              }}
              onComplete={() => {
                if (canEdit()) actions.complete(task(), props.surface);
              }}
              onPlan={() => {
                if (canEdit() && sessionsEnabled() && !task().completed)
                  openPlanTime({ id: taskId, name: task().title });
              }}
              onRemove={() => {
                if (!canRemove()) return;
                membership?.preferences.remove(taskId, props.surface);
                props.onClose();
              }}
              onClose={props.onClose}
            />
          );
        }}
      </TaskEditAccess>
    </Suspense>
  );
}

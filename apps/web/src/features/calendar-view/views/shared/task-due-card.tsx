import {
  TaskCardField,
  TaskCardHeader,
} from '@app/features/calendar/components/tasks/TaskCard';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { taskPropertyOf } from '@app/features/calendar/utils/calendar-task-entity';
import { t } from '@app/lib/i18n';
import {
  buildDueDateDefaultProperty,
  buildStartDateDefaultProperty,
} from '@entity/extractors-property';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import CalendarXIcon from '@icon/system/regular/calendar-x.svg';
import FlagIcon from '@icon/system/regular/flag.svg';
import { Property } from '@property';
import type { PropertySaveFn } from '@property/core/context';
import { StartDueDateEditor } from '@property/editors/popover/StartDueEditor';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { hasValue, isDateProperty } from '@property/utils';
import { Button, Skeleton } from '@ui';
import { Show, Suspense } from 'solid-js';

/** Deadline content; the owner supplies access and writes, and each picker owns rollback. */
export function TaskDueCard(props: {
  task: CalendarTaskItem;
  canEdit: boolean;
  canComplete: boolean;
  canPlan: boolean;
  /** Whether the task is on the calendar only because I added it. */
  canRemove?: boolean;
  overdue: boolean;
  onSave: PropertySaveFn;
  onOpen: () => void;
  onComplete: () => void;
  onClose: () => void;
  onPlan: () => void;
  onRemove?: () => void;
}) {
  const due = () =>
    taskPropertyOf(props.task.entity, SYSTEM_PROPERTY_IDS.DUE_DATE) ??
    buildDueDateDefaultProperty();
  const start = () => {
    const property =
      taskPropertyOf(props.task.entity, SYSTEM_PROPERTY_IDS.START_DATE) ??
      buildStartDateDefaultProperty();
    return isDateProperty(property) ? property : undefined;
  };
  const project = () =>
    taskPropertyOf(props.task.entity, SYSTEM_PROPERTY_IDS.PROJECT);
  const assignee = () =>
    taskPropertyOf(props.task.entity, SYSTEM_PROPERTY_IDS.ASSIGNEES);
  const heading = () => {
    if (props.task.completed) return t('calendar.completedDueDate');
    if (!props.canEdit) return t('calendar.viewOnlyDueDate');
    return t('calendar.dueDateTitle');
  };
  const editable = () => props.canEdit && !props.task.completed;
  return (
    <div class="flex min-w-0 flex-col gap-4">
      <TaskCardHeader
        heading={heading()}
        task={props.task}
        canComplete={props.canComplete}
        onComplete={props.onComplete}
        onOpen={props.onOpen}
        onClose={props.onClose}
      />
      <div class="flex flex-col gap-1">
        <TaskCardField label={t('calendar.dueLabel')}>
          <Property.Root
            property={due()}
            canEdit={editable()}
            onSave={props.onSave}
          >
            {(shown) => (
              <>
                <Property.Pill
                  class="w-fit"
                  aria-label={
                    editable() ? t('calendar.changeDueDate') : undefined
                  }
                >
                  <FlagIcon class="size-3 shrink-0" />
                  <Property.Text
                    property={shown()}
                    fallback={t('calendar.noDueDate')}
                  />
                  <Property.Caret />
                </Property.Pill>
                <Show when={editable()}>
                  <StartDueDateEditor
                    field="due"
                    other={start}
                    saveOther={(property, value) =>
                      props.onSave(property, value)
                    }
                  />
                </Show>
              </>
            )}
          </Property.Root>
        </TaskCardField>
        <Show when={props.overdue && !props.task.completed}>
          <TaskCardField label="">
            <span class="text-xs text-failure">
              {t('calendar.taskOverdue')}
            </span>
          </TaskCardField>
        </Show>
        <Show when={project()}>
          {(property) => (
            <Show when={hasValue(property())}>
              <TaskCardField label={t('calendar.taskProjectLabel')}>
                <Suspense fallback={<Skeleton.Line class="w-24" />}>
                  <Property.Root property={property()}>
                    {(shown) => (
                      <Property.Tooltip property={shown()}>
                        <Property.Pill class="w-fit">
                          <Property.Text
                            property={shown()}
                            resolveSingleEntity
                          />
                        </Property.Pill>
                      </Property.Tooltip>
                    )}
                  </Property.Root>
                </Suspense>
              </TaskCardField>
            </Show>
          )}
        </Show>
        <Show when={assignee()}>
          {(property) => (
            <Show when={hasValue(property())}>
              <TaskCardField label={t('calendar.taskAssigneeLabel')}>
                <Suspense fallback={<Skeleton.Line class="w-24" />}>
                  <Property.Root property={property()}>
                    {(shown) => (
                      <Property.Tooltip property={shown()}>
                        <Property.Pill class="w-fit">
                          <Property.UserStack property={shown()} maxUsers={3} />
                          <span class="min-w-0 truncate">
                            <Property.Text property={shown()} />
                          </span>
                        </Property.Pill>
                      </Property.Tooltip>
                    )}
                  </Property.Root>
                </Suspense>
              </TaskCardField>
            </Show>
          )}
        </Show>
      </div>
      <Show when={(props.canPlan && !props.task.completed) || props.canRemove}>
        <div class="flex flex-wrap items-center gap-2 border-t border-edge-divider pt-3">
          <Show when={props.canPlan && !props.task.completed}>
            <Button variant="secondary" size="md" onClick={props.onPlan}>
              <CalendarIcon class="size-4" />
              {t('timeTracking.planTitle')}
            </Button>
          </Show>
          <Show when={props.canRemove}>
            <Button
              variant="secondary"
              size="md"
              onClick={() => props.onRemove?.()}
            >
              <CalendarXIcon class="size-4" />
              {t('calendar.removeTaskFromCalendar')}
            </Button>
          </Show>
        </div>
      </Show>
    </div>
  );
}

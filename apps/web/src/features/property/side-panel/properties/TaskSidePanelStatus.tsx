import {
  resolveTaskStatusId,
  TaskStatusIcon,
} from '@core/component/TaskStatusIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Property } from '@property';
import { createTaskDependencyQuery } from '@property/queries/task-dependencies';
import { isOpenStatus } from '../../core/task-dependencies';
import { SYSTEM_PROPERTY_IDS } from '../../identifiers';
import type { PropertyApiValues, Property as PropertyValue } from '../../types';
import { getSelectedTaskStatus } from '../../utils';
import { propertyDisplayName } from '../../utils/system-labels';
import { TaskDependencyHoverCard } from '../../views/task-dependency-hover-card';
import { TaskDependencyPills } from '../../views/task-dependency-pills';

export function TaskSidePanelStatusIcon(props: {
  property: PropertyValue;
  taskId: string;
}) {
  const query = createTaskDependencyQuery(() => props.taskId);
  const status = () => getSelectedTaskStatus(props.property);
  const blocked = () => query.data?.taskDependencies?.isBlocked;
  return (
    <TaskDependencyHoverCard
      taskId={props.taskId}
      disabled={!blocked() || !isOpenStatus(resolveTaskStatusId(status()))}
      class="size-3 shrink-0 touch:size-4"
    >
      <TaskStatusIcon
        status={status()}
        blocked={blocked()}
        size="fill"
        badgeSize={isTouchDevice() ? 'md' : 'sm'}
        decorative
      />
    </TaskDependencyHoverCard>
  );
}

export function TaskSidePanelDependencyRow(props: {
  property: PropertyValue;
  properties: () => PropertyValue[];
  taskId: string;
  canEdit: boolean;
  onSave: (
    property: PropertyValue,
    value: PropertyApiValues
  ) => Promise<unknown>;
}) {
  return (
    <div class="contents group/property-row">
      <span class="min-w-0 self-center truncate text-ink-muted">
        {propertyDisplayName(props.property)}
      </span>
      <div class="min-w-0 max-w-full self-center">
        <TaskDependencyPills
          taskId={props.taskId}
          properties={props.properties}
          direction={
            props.property.propertyDefinitionId ===
            SYSTEM_PROPERTY_IDS.DEPENDS_ON
              ? 'blockers'
              : 'dependents'
          }
          showEmpty
          showDoneBlockers
          canEdit={props.canEdit}
          onSave={props.onSave}
        />
      </div>
    </div>
  );
}

export function TaskSidePanelStatusEditor(props: { taskId: string }) {
  return <Property.PopoverEditor taskId={props.taskId} />;
}

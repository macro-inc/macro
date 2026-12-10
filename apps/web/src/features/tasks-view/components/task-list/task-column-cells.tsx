import { Entity, OwnerLabel, type TaskEntityWithProperties } from '@entity';
import {
  buildStartDateDefaultProperty,
  soupPropertyToProperty,
} from '@entity/extractors-property';
import { getTaskDueDate, isTaskClosed } from '@entity/utils/task-properties';
import CalendarIcon from '@icon/system/regular/calendar.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import ProjectIcon from '@icon/system/regular/cube.svg';
import UserPlusIcon from '@icon/system/regular/user-plus.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { ListPropertyValue } from '@property/component/ListPropertyValue';
import { usePropertiesContext } from '@property/context/PropertiesContext';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { isDateProperty } from '@property/utils';
import { formatStartDueCompact, startDueOf } from '@property/utils/start-due';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { cn } from '@ui/utils/classname';
import { type Component, type ComponentProps, type JSX, Show } from 'solid-js';
import type {
  TASK_BUILTIN_COLUMNS,
  TaskBuiltinColumnId,
} from '../../core/task-columns';
import {
  type DateBucketBoundaries,
  taskDueDateUrgency,
} from '../../core/task-due-date';
import type { TaskSortId } from '../../types';
import {
  TASK_ASSIGNEES_COLUMN,
  TASK_DUE_DATE_COLUMN,
  TASK_PROJECT_COLUMN,
  type TaskGridColumn,
} from './task-grid-template';

/** A built-in column as a task list draws it: its entry in the registry. */
export type TaskListColumn = (typeof TASK_BUILTIN_COLUMNS)[number];

/** What a task row gives each of its cells. Every field is live. */
export type TaskCellRow = {
  readonly entity: TaskEntityWithProperties;
  /** The task's properties by definition id. */
  readonly properties: ReadonlyMap<string, Property>;
  readonly calendar: DateBucketBoundaries;
  readonly startDateEnabled: boolean;
  readonly hasNotifications: boolean;
  readonly onFilterByAssignee?: (userId: string) => void;
  readonly onFilterByProject?: (projectId: string) => void;
};

type IconComponent = Component<ComponentProps<'svg'>>;

/**
 * A column's header, less its label and grid area, which come from the
 * column. `label` shows the label, and the icon once the list is narrow;
 * `icon` shows the icon at every width, with the label in a tooltip.
 */
export type TaskColumnHeader =
  | {
      kind: 'label';
      narrowIcon: IconComponent;
      /** The sort a click sets; a second click sets `reverseSortId`. */
      sortId?: TaskSortId;
      reverseSortId?: TaskSortId;
      align?: 'end';
      class?: string;
    }
  | { kind: 'icon'; icon: IconComponent; class?: string };

export type TaskColumnRenderer = {
  header: TaskColumnHeader;
  /** The column's cell in a row, grid slot included. */
  Cell: Component<{ row: TaskCellRow }>;
};

const EPOCH = new Date(0).toISOString();

/**
 * Build a placeholder Property for a column when the entity doesn't yet have
 * the property attached. Lets the editor open and create the property on save.
 */
function buildStubProperty(col: TaskGridColumn): Property {
  const stubSoup: SoupProperty = {
    id: `pending:${col.defId}`,
    definition: {
      id: col.defId,
      display_name: col.label,
      data_type: col.dataType,
      is_metadata: false,
      is_multi_select: col.isMultiSelect,
      is_system: true,
      owner: { scope: 'system' },
      specific_entity_type: col.specificEntityType,
      created_at: EPOCH,
      updated_at: EPOCH,
    },
  };
  return soupPropertyToProperty(stubSoup);
}

const propertyOf = (row: TaskCellRow, column: TaskGridColumn) =>
  row.properties.get(column.defId) ?? buildStubProperty(column);

/**
 * A task's Due date: coloured when it is close or overdue. With start dates
 * it reads as the Start to Due range and opens the Due date's own picker.
 */
export function TaskDueDateValue(props: { row: TaskCellRow }) {
  const context = usePropertiesContext();
  const due = () => props.row.properties.get(TASK_DUE_DATE_COLUMN.defId);
  const startProperty = () => {
    const property =
      props.row.properties.get(SYSTEM_PROPERTY_IDS.START_DATE) ??
      buildStartDateDefaultProperty();
    return isDateProperty(property) ? property : undefined;
  };
  const rangeText = () => {
    if (!props.row.startDateEnabled) return undefined;
    return formatStartDueCompact(startDueOf(startProperty(), due()));
  };
  const editor = startDueEditorFor({
    field: 'due',
    enabled: () => props.row.startDateEnabled,
    other: startProperty,
    saveOther: (property, value) =>
      context.saveHandler.saveProperty(property, value),
  });
  const urgencyClass = () => {
    const property = due();
    const urgency = taskDueDateUrgency(
      getTaskDueDate(props.row.entity),
      isTaskClosed(props.row.entity),
      props.row.calendar,
      props.row.startDateEnabled &&
        property &&
        isDateProperty(property) &&
        property.hasTime
        ? { now: Date.now() }
        : undefined
    );
    return cn({
      'text-failure': urgency === 'danger',
      'text-warning light-mode:text-[color-mix(in_srgb,var(--color-warning)_60%,var(--color-ink))]':
        urgency === 'warning',
      'text-ink-muted': !urgency,
    });
  };

  return (
    <ListPropertyValue
      entityId={props.row.entity.id}
      property={propertyOf(props.row, TASK_DUE_DATE_COLUMN)}
      class={urgencyClass()}
      valueText={rangeText()}
      editor={editor}
    />
  );
}

/** The grid slot of a cell that shows one property's value. */
function PropertySlot(props: {
  column: TaskBuiltinColumnId;
  children: JSX.Element;
}) {
  return (
    <Entity.Slot
      placement={props.column}
      data-column={props.column}
      class="ms-2 flex items-center min-w-0 text-xs ph-no-capture @container/slot @max-[840px]/u-list:justify-center"
    >
      {props.children}
    </Entity.Slot>
  );
}

/**
 * How each built-in column draws its header and its cell. A column added to
 * `TASK_BUILTIN_COLUMNS` without an entry here fails type-check.
 */
export const TASK_COLUMN_RENDERERS: Record<
  TaskBuiltinColumnId,
  TaskColumnRenderer
> = {
  dueDate: {
    header: {
      kind: 'label',
      narrowIcon: CalendarIcon,
      sortId: 'due_date_earliest',
      reverseSortId: 'due_date_latest',
    },
    Cell: (props) => (
      <PropertySlot column="dueDate">
        <TaskDueDateValue row={props.row} />
      </PropertySlot>
    ),
  },
  initiative: {
    header: { kind: 'label', narrowIcon: ProjectIcon },
    Cell: (props) => (
      <PropertySlot column="initiative">
        <ListPropertyValue
          entityId={props.row.entity.id}
          property={propertyOf(props.row, TASK_PROJECT_COLUMN)}
          onFilterByEntity={props.row.onFilterByProject}
        />
      </PropertySlot>
    ),
  },
  assignees: {
    header: {
      kind: 'label',
      narrowIcon: UsersIcon,
      class: '@max-[840px]/u-list:justify-start @max-[840px]/u-list:pl-1',
    },
    Cell: (props) => (
      <PropertySlot column="assignees">
        <ListPropertyValue
          entityId={props.row.entity.id}
          property={propertyOf(props.row, TASK_ASSIGNEES_COLUMN)}
          onFilterByEntity={props.row.onFilterByAssignee}
        />
      </PropertySlot>
    ),
  },
  timestamp: {
    header: {
      kind: 'label',
      narrowIcon: ClockIcon,
      sortId: 'updated_at',
      align: 'end',
      class: 'task-updated-cell',
    },
    Cell: (props) => (
      <Entity.Slot
        placement="timestamp"
        data-column="timestamp"
        class="task-updated-cell ms-2 whitespace-nowrap text-xs text-right text-ink-extra-muted font-light"
      >
        <Show when={!props.row.hasNotifications}>
          <Entity.Timestamp entity={props.row.entity} />
        </Show>
      </Entity.Slot>
    ),
  },
  createdBy: {
    header: { kind: 'icon', icon: UserPlusIcon, class: 'task-creator-cell' },
    Cell: (props) => (
      <Entity.Slot
        placement="createdBy"
        data-column="createdBy"
        class="task-creator-cell ms-2 flex items-center justify-end min-w-0 text-xs text-ink-muted ph-no-capture"
      >
        <OwnerLabel
          ownerId={props.row.entity.ownerId}
          viewerLabel="Me"
          iconOnly
          iconClass="@max-[840px]/u-list:size-5"
        />
      </Entity.Slot>
    ),
  },
};

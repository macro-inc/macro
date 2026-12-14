import { t } from '@app/lib/i18n';
import { Entity, OwnerLabel, type TaskEntityWithProperties } from '@entity';
import {
  buildStartDateDefaultProperty,
  soupPropertyToProperty,
} from '@entity/extractors-property';
import { EntityReferenceProperties } from '@entity/extractors-property/entity-reference-properties';
import { getTaskDueDate, isTaskClosed } from '@entity/utils/task-properties';
import CalendarIcon from '@icon/system/regular/calendar.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import ProjectIcon from '@icon/system/regular/cube.svg';
import TaskIcon from '@icon/system/regular/list-checks.svg';
import TagIcon from '@icon/system/regular/tag-simple.svg';
import UserPlusIcon from '@icon/system/regular/user-plus.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { ListPropertyValue } from '@property/component/ListPropertyValue';
import { usePropertiesContext } from '@property/context/PropertiesContext';
import { propertyFromPendingDefinition } from '@property/core/pending-properties';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { EntityRowTags } from '@property/tags';
import type { Property } from '@property/types';
import { isDateProperty } from '@property/utils';
import { formatStartDueCompact, startDueOf } from '@property/utils/start-due';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { cn } from '@ui/utils/classname';
import {
  type Component,
  type ComponentProps,
  createMemo,
  type JSX,
  Show,
} from 'solid-js';
import type {
  PersonCellVariant,
  TaskBuiltinColumnId,
  TaskListColumn,
} from '../../core/task-columns';
import {
  type DateBucketBoundaries,
  taskDueDateUrgency,
} from '../../core/task-due-date';
import { useTasksView } from '../../tasks-view-context';
import type { TaskSortId } from '../../types';
import {
  TASK_ASSIGNEES_COLUMN,
  TASK_DUE_DATE_COLUMN,
  TASK_PROJECT_COLUMN,
  type TaskGridColumn,
  taskColumnCssName,
  taskColumnFlipKey,
} from './task-grid-template';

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
  readonly onFilterByTag?: (optionId: string) => void;
};

type IconComponent = Component<ComponentProps<'svg'>>;

/**
 * A column's header, less its label and grid area, which come from the
 * column. It shows the label, and the icon once the list is narrow.
 */
export type TaskColumnHeader = {
  /** None for a custom column: it shows only in table mode, which never narrows. */
  narrowIcon?: IconComponent;
  /** Shows `narrowIcon` at every width, with the label in a tooltip. */
  iconOnly?: boolean;
  /** The sort a click sets; a second click sets `reverseSortId`. */
  sortId?: TaskSortId;
  reverseSortId?: TaskSortId;
  align?: 'end';
  class?: string;
};

export type TaskColumnRenderer = {
  /** A column of people has a header for each of its variants. */
  header:
    | TaskColumnHeader
    | { people: Record<PersonCellVariant, TaskColumnHeader> };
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
  column: string;
  row: TaskCellRow;
  /** The slot's grid area, for a column whose id is not a CSS name. */
  area?: string;
  /** Draw the value as a narrow list does: people as avatars alone. */
  avatarsOnly?: boolean;
  children: JSX.Element;
}) {
  return (
    <Entity.Slot
      placement={props.area ?? props.column}
      data-column={props.column}
      data-flip-key={taskColumnFlipKey(props.row.entity.id, props.column)}
      class={cn(
        'ms-2 flex items-center min-w-0 text-xs ph-no-capture @container/slot @max-[840px]/u-list:justify-center',
        props.avatarsOnly && 'task-avatars-only'
      )}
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
      narrowIcon: CalendarIcon,
      sortId: 'due_date_earliest',
      reverseSortId: 'due_date_latest',
    },
    Cell: (props) => (
      <PropertySlot column="dueDate" row={props.row}>
        <TaskDueDateValue row={props.row} />
      </PropertySlot>
    ),
  },
  initiative: {
    header: { narrowIcon: ProjectIcon },
    Cell: (props) => (
      <PropertySlot column="initiative" row={props.row}>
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
      people: {
        name: {
          narrowIcon: UsersIcon,
          class: '@max-[840px]/u-list:justify-start @max-[840px]/u-list:pl-1',
        },
        avatar: { narrowIcon: UsersIcon, iconOnly: true },
      },
    },
    Cell: (props) => {
      const { columns } = useTasksView();
      return (
        <PropertySlot
          column="assignees"
          row={props.row}
          avatarsOnly={columns.personVariant('assignees') === 'avatar'}
        >
          <ListPropertyValue
            entityId={props.row.entity.id}
            property={propertyOf(props.row, TASK_ASSIGNEES_COLUMN)}
            onFilterByEntity={props.row.onFilterByAssignee}
          />
        </PropertySlot>
      );
    },
  },
  tags: {
    header: { narrowIcon: TagIcon },
    Cell: (props) => (
      <Entity.Slot
        placement="tags"
        data-column="tags"
        data-flip-key={taskColumnFlipKey(props.row.entity.id, 'tags')}
        class="task-tags-cell ms-2 flex min-w-0 items-center overflow-hidden text-xs"
      >
        <EntityRowTags
          entityId={props.row.entity.id}
          entityType={EntityType.TASK}
          properties={props.row.entity.properties}
          onFilterByTag={props.row.onFilterByTag}
        />
      </Entity.Slot>
    ),
  },
  parentTask: {
    header: { narrowIcon: TaskIcon },
    Cell: (props) => (
      <Entity.Slot
        placement="parentTask"
        data-column="parentTask"
        data-flip-key={taskColumnFlipKey(props.row.entity.id, 'parentTask')}
        class="ms-2 flex min-w-0 items-center overflow-hidden text-xs"
      >
        <EntityReferenceProperties
          entity={props.row.entity}
          propertyIds={[SYSTEM_PROPERTY_IDS.PARENT_TASK]}
          compact={false}
        />
      </Entity.Slot>
    ),
  },
  timestamp: {
    header: {
      narrowIcon: ClockIcon,
      sortId: 'updated_at',
      align: 'end',
      // Room before the resize line or the list's end, as its cells have.
      class: 'task-updated-cell pe-3',
    },
    Cell: (props) => (
      <Entity.Slot
        placement="timestamp"
        data-column="timestamp"
        data-flip-key={taskColumnFlipKey(props.row.entity.id, 'timestamp')}
        class="task-updated-cell ms-2 pe-3 whitespace-nowrap text-xs text-right text-ink-extra-muted font-light"
      >
        <Show when={!props.row.hasNotifications}>
          <Entity.Timestamp entity={props.row.entity} />
        </Show>
      </Entity.Slot>
    ),
  },
  createdBy: {
    header: {
      people: {
        name: { narrowIcon: UserPlusIcon, class: 'task-creator-cell' },
        avatar: {
          narrowIcon: UserPlusIcon,
          iconOnly: true,
          align: 'end',
          class: 'task-creator-cell',
        },
      },
    },
    Cell: (props) => {
      const { columns } = useTasksView();
      const avatarOnly = () => columns.personVariant('createdBy') === 'avatar';
      return (
        <Entity.Slot
          placement="createdBy"
          data-column="createdBy"
          data-flip-key={taskColumnFlipKey(props.row.entity.id, 'createdBy')}
          class={cn(
            'task-creator-cell ms-2 flex items-center min-w-0 text-xs text-ink-muted ph-no-capture',
            avatarOnly() ? 'justify-end' : 'justify-start'
          )}
        >
          <OwnerLabel
            ownerId={props.row.entity.ownerId}
            viewerLabel={t('viewMenus.me')}
            iconOnly={avatarOnly()}
            nameTooltip
            iconClass="@max-[840px]/u-list:size-5"
          />
        </Entity.Slot>
      );
    },
  },
};

const CUSTOM_PROPERTY_HEADER: TaskColumnHeader = {};

/**
 * A column's header: a built-in's own, the one for its variant in a column
 * of people, or a plain label for a custom property.
 */
export function taskColumnHeader(
  column: TaskListColumn,
  personVariant: (id: string) => PersonCellVariant
): TaskColumnHeader {
  if (column.kind === 'property') return CUSTOM_PROPERTY_HEADER;

  const header = TASK_COLUMN_RENDERERS[column.id].header;
  return 'people' in header ? header.people[personVariant(column.id)] : header;
}

/**
 * The cell of a custom property column, the same for every one: the task's
 * value, or an empty one made from the definition, so the editor opens and
 * the first save creates the value.
 */
function CustomPropertyCell(props: {
  column: Extract<TaskListColumn, { kind: 'property' }>;
  row: TaskCellRow;
}) {
  const property = createMemo(() => {
    const definition = props.column.definition;
    const stored = props.row.properties.get(definition.id);
    if (!stored) return propertyFromPendingDefinition(definition);

    // A row's copy of a custom property has no options, so a select would
    // show option ids, and names the system as its owner.
    return {
      ...stored,
      options: stored.options ?? definition.options,
      owner: definition.owner,
    };
  });

  return (
    <PropertySlot
      column={props.column.id}
      row={props.row}
      area={taskColumnCssName(props.column.id)}
    >
      <Show when={property()}>
        {(shown) => (
          <ListPropertyValue
            entityId={props.row.entity.id}
            property={shown()}
          />
        )}
      </Show>
    </PropertySlot>
  );
}

/** A column's cell in a row, grid slot included. */
export function TaskColumnCell(props: {
  column: TaskListColumn;
  row: TaskCellRow;
}) {
  // A row keys its cells by column id, so a cell keeps its column's id and
  // kind. The column object itself can change (a property definition's edited
  // options), so the property cell reads it through props.
  if (props.column.kind === 'property') {
    return <CustomPropertyCell column={props.column} row={props.row} />;
  }

  const Cell = TASK_COLUMN_RENDERERS[props.column.id].Cell;
  return <Cell row={props.row} />;
}

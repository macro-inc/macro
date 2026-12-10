import { useRegisterPriorityCollapseItem } from '@app/components/priority-collapse/createPriorityCollapser';
import {
  createPriorityCollapseController,
  PriorityCollapseOverflowSensor,
} from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import { TaskTimerCount } from '@app/features/time-tracking/task-timer-count';
import { t } from '@app/lib/i18n';
import type { TreeRowRails } from '@app/util/tree';
import {
  Entity,
  isProjectContainedEntity,
  MultiSelectCheckbox,
  OwnerLabel,
  ProjectBreadCrumb,
  type TaskEntityWithProperties,
  UnreadIndicator,
} from '@entity';
import { SharedBadgeSmall } from '@entity/components/Badges';
import { NarrowLayout } from '@entity/composed/list-entity/narrow-layout';
import type { LayoutProps } from '@entity/composed/list-entity/shared';
import {
  buildStartDateDefaultProperty,
  soupPropertyToProperty,
} from '@entity/extractors-property';
import { EntityReferenceProperties } from '@entity/extractors-property/entity-reference-properties';
import { TaskPropertyControl } from '@entity/extractors-property/task-property-control';
import { getTaskDueDate, isTaskClosed } from '@entity/utils/task-properties';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { ListPropertyValue } from '@property/component/ListPropertyValue';
import { Modals } from '@property/component/modal';
import {
  PropertiesProvider,
  type PropertySaveHandler,
} from '@property/context/PropertiesContext';
import type { TaskDependencyLoad } from '@property/context/task-dependency-load';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { EntityRowTags } from '@property/tags';
import type { Property, PropertyApiValues } from '@property/types';
import { isDateProperty } from '@property/utils';
import { formatStartDueCompact, startDueOf } from '@property/utils/start-due';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { Button, type TreeRailGeometry, TreeRails } from '@ui';
import { cn } from '@ui/utils/classname';
import {
  type Accessor,
  createMemo,
  For,
  Match,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import {
  type DateBucketBoundaries,
  taskDueDateUrgency,
} from '../../core/task-due-date';
import {
  TASK_DUE_DATE_COLUMN,
  TASK_GRID_COLUMNS,
  TASK_LIST_COLUMNS,
  TASK_PROJECT_COLUMN,
  type TaskGridColumn,
  taskGridTemplate,
} from './task-grid-template';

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

type TaskGridLayoutProps = Omit<LayoutProps, 'entity'> & {
  entity: TaskEntityWithProperties;
  onFilterByTag?: (optionId: string) => void;
  onFilterByAssignee?: (userId: string) => void;
  onFilterByProject?: (projectId: string) => void;
  compact?: boolean;
  calendar: Accessor<DateBucketBoundaries>;
  referencePropertyIds?: readonly string[];
  dependencyLoad?: TaskDependencyLoad;
  showAssignees?: boolean;
  /** The row's depth in the tree layout, 0 at the top; none in other layouts. */
  treeDepth?: number;
  /** Whether the row's subtasks show; none for a row without subtasks. */
  treeExpanded?: boolean;
  onTreeToggle?: () => void;
  /** The thread lines the row draws in the tree layout. */
  treeRails?: TreeRowRails;
};

/**
 * Where a tree row's thread lines sit, from the start of the tree lead and
 * the top of the row. A rail runs down from the centre of a caret. The caret
 * is a 1.5rem round button, centred in the row's 2.5rem first line, 0.125rem
 * below the row's top. Priority is a button of the same size. Lines stop
 * 0.125rem short of the button they point at, so they stay clear of its
 * hover circle.
 */
function taskTreeRailGeometry(hasCaret: boolean): TreeRailGeometry {
  return {
    left: 'calc(0.75rem - var(--channel-rail-width) / 2)',
    step: 'var(--task-tree-step)',
    // To the row's caret, one step in. A row without one leaves the caret's
    // width empty, so the elbow crosses it to Priority, two steps in.
    elbowWidth: hasCaret
      ? 'calc(var(--task-tree-step) - 0.875rem)'
      : 'calc(2 * var(--task-tree-step) - 0.875rem)',
    elbowHeight: '1.375rem',
    startTop: '2.25rem',
  };
}

/**
 * The tree layout's thread lines for one row, from its parents' carets to
 * its own. The box has no `left`, so it starts where the row's content
 * starts, at the tree lead, yet spans the whole row's height: lines of rows
 * that touch join. It sits outside the content's overflow clip.
 */
function TaskTreeRails(props: { rails: TreeRowRails; hasCaret: boolean }) {
  return (
    <div
      class="pointer-events-none absolute inset-y-0 isolate w-0"
      aria-hidden="true"
    >
      <TreeRails
        ancestorRails={props.rails.ancestorRails}
        startsRail={props.rails.startsRail}
        geometry={taskTreeRailGeometry(props.hasCaret)}
      />
    </div>
  );
}

/**
 * Whether a tree row keeps a caret's width before Priority. A row with
 * subtasks has its caret there. A subtask without subtasks leaves it empty:
 * its thread line runs through it, and its Priority lines up with a subtask
 * beside it that has a caret. A top-level row without subtasks keeps none,
 * so it starts where it does in the list layout.
 */
export function hasTaskTreeLead(
  depth: number | undefined,
  expanded: boolean | undefined
): boolean {
  return depth !== undefined && (depth > 0 || expanded !== undefined);
}

/**
 * The tree layout's start of a row, after its checkbox: the indent for its
 * depth, then the caret that shows or hides its subtasks, or the caret's
 * width left empty. Priority follows 0.25rem after, so one indent step is
 * 1.75rem and a subtask's caret sits under its parent's Priority.
 */
function TaskTreeLead(props: {
  depth: number;
  expanded?: boolean;
  taskName: string;
  onToggle?: () => void;
}) {
  return (
    <span
      // The negative margin takes back all but 0.25rem of the content's gap.
      class="task-tree-lead -me-1 box-content flex size-6 shrink-0"
      style={{ '--task-tree-depth': props.depth }}
    >
      <Show when={props.expanded !== undefined}>
        <Button
          variant="ghost"
          size="icon-xs"
          tabIndex={-1}
          aria-expanded={props.expanded}
          aria-label={t('viewMenus.subtasksOf', {
            name: props.taskName || t('entityActions.taskUntitled'),
          })}
          onMouseDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            // The row's own click opens the task.
            event.stopPropagation();
            props.onToggle?.();
          }}
        >
          <CaretRightIcon
            class={cn(
              'size-4 transition-transform',
              props.expanded && 'rotate-90'
            )}
          />
        </Button>
      </Show>
    </span>
  );
}

export function TaskGridLayout(props: TaskGridLayoutProps) {
  const entity = () => props.entity;

  const propertyMap = createMemo(() => {
    const map = new Map<string, Property>();
    for (const sp of entity().properties ?? []) {
      try {
        const property = soupPropertyToProperty(sp);
        map.set(property.propertyDefinitionId, property);
      } catch (error) {
        console.warn('Skipping property with unsupported type', error);
      }
    }
    return map;
  });

  const properties = createMemo(() => Array.from(propertyMap().values()));
  const collapseController = createPriorityCollapseController();
  const columns = () =>
    TASK_LIST_COLUMNS.filter(
      (column) =>
        (column !== 'indicator' || !props.hideCheckbox) &&
        (column !== 'initiative' || props.showProject === true) &&
        (column !== 'assignees' || props.showAssignees !== false)
    );
  const propertyColumns = () =>
    columns().flatMap((id) =>
      [TASK_PROJECT_COLUMN, ...TASK_GRID_COLUMNS].filter(
        (column) => column.id === id
      )
    );

  const propertyFilter = (id: TaskGridColumn['id']) => {
    if (id === 'assignees') return props.onFilterByAssignee;
    if (id === 'initiative') return props.onFilterByProject;
  };

  const saveMutation = useBulkSaveEntityPropertiesMutation();

  const saveOne = (property: Property, apiValues: PropertyApiValues) =>
    saveMutation.mutateAsync({
      properties: [
        {
          entityId: props.entity.id,
          entityType: EntityType.TASK,
          property,
          apiValues,
        },
      ],
    });

  const saveHandler: PropertySaveHandler = {
    saveProperty: (property, value) => saveOne(property, value),
    saveDate: (property, date) =>
      saveOne(property, { valueType: 'DATE', value: date }),
  };

  // With start dates the due date cell reads as the range and opens the Due
  // date's own picker.
  const startDateEnabled = useStartDateEnabled();
  const startProperty = () => {
    const property =
      propertyMap().get(SYSTEM_PROPERTY_IDS.START_DATE) ??
      buildStartDateDefaultProperty();
    return isDateProperty(property) ? property : undefined;
  };
  const dueDatesText = () => {
    if (!startDateEnabled()) return undefined;
    return formatStartDueCompact(
      startDueOf(startProperty(), propertyMap().get(TASK_DUE_DATE_COLUMN.defId))
    );
  };
  const dueDatesEditor = startDueEditorFor({
    field: 'due',
    enabled: startDateEnabled,
    other: startProperty,
    saveOther: (property, value) => saveOne(property, value),
  });

  const dueDateClass = () => {
    const due = propertyMap().get(TASK_DUE_DATE_COLUMN.defId);
    const urgency = taskDueDateUrgency(
      getTaskDueDate(props.entity),
      isTaskClosed(props.entity),
      props.calendar(),
      startDateEnabled() && due && isDateProperty(due) && due.hasTime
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
    <PropertiesProvider
      entityId={props.entity.id}
      entityType={EntityType.TASK}
      canEdit={true}
      properties={properties}
      onRefresh={() => {}}
      onPropertyAdded={() => {}}
      onPropertyDeleted={() => {}}
      saveHandler={saveHandler}
    >
      <Switch>
        <Match when={props.compact}>
          <NarrowLayout {...props}>
            <TaskTimerCount taskId={props.entity.id} compact />
            <div class="w-8 min-w-0">
              <ListPropertyValue
                entityId={props.entity.id}
                property={
                  propertyMap().get(TASK_DUE_DATE_COLUMN.defId) ??
                  buildStubProperty(TASK_DUE_DATE_COLUMN)
                }
                class={dueDateClass()}
                valueText={dueDatesText()}
                editor={dueDatesEditor}
              />
            </div>
          </NarrowLayout>
        </Match>
        <Match when={true}>
          <Entity.Layout
            class={cn(
              'task-grid-row task-grid-icon-creator w-full min-h-[inherit] items-center text-sm px-2',
              startDateEnabled() && 'task-grid-dates',
              'gap-2 grid grid-rows-[1fr]'
            )}
            style={taskGridTemplate(columns())}
          >
            <Show when={!props.hideCheckbox}>
              <Entity.Slot
                placement="indicator"
                class="relative size-full group"
              >
                <div class="absolute inset-0 grid place-items-center group-hover:opacity-0">
                  <UnreadIndicator active={props.unread} />
                </div>
                <div
                  class={cn(
                    'absolute inset-0 grid place-items-center opacity-0 group-hover:opacity-100',
                    {
                      'opacity-100': props.checked,
                    }
                  )}
                >
                  <MultiSelectCheckbox
                    checked={props.checked}
                    onChecked={props.onChecked}
                  />
                </div>
              </Entity.Slot>
            </Show>

            <Entity.Slot
              placement="content"
              ref={collapseController.setRow}
              class={cn(
                'ph-no-capture min-w-0 font-medium',
                !props.hideCheckbox && 'ms-2'
              )}
            >
              <Show when={props.treeRails}>
                {(rails) => (
                  <TaskTreeRails
                    rails={rails()}
                    hasCaret={props.treeExpanded !== undefined}
                  />
                )}
              </Show>
              <PriorityCollapseOverflowSensor
                controller={collapseController}
                truncateAsLastResort
                class="w-full min-w-0 overflow-hidden"
                contentClass="flex min-w-full items-center gap-2"
              >
                <Show
                  when={hasTaskTreeLead(props.treeDepth, props.treeExpanded)}
                >
                  <TaskTreeLead
                    depth={props.treeDepth ?? 0}
                    expanded={props.treeExpanded}
                    taskName={props.entity.name}
                    onToggle={props.onTreeToggle}
                  />
                </Show>
                <TaskPropertyControl
                  entity={props.entity}
                  property="priority"
                />
                <div class="-mr-1 flex shrink-0 items-center touch:-mr-2">
                  <TaskPropertyControl
                    entity={props.entity}
                    property="status"
                  />
                </div>
                <span class="flex min-w-0 flex-1 items-center gap-1">
                  <span class="min-w-0 truncate">
                    <Entity.Title entity={props.entity} />
                  </span>
                  <TaskTimerCount taskId={props.entity.id} />
                  <Show when={props.isShared}>
                    <span class="task-shared-badge hidden shrink-0">
                      <SharedBadgeSmall ownerId={props.entity.ownerId} />
                    </span>
                  </Show>
                </span>
                <Show
                  when={isProjectContainedEntity(props.entity) && props.entity}
                >
                  {(entity) => {
                    const collapsed = useRegisterPriorityCollapseItem(
                      collapseController.collapser,
                      { id: 'folder', priority: Number.MIN_SAFE_INTEGER }
                    );
                    return (
                      <span class="ph-no-capture text-ink text-xs shrink-0">
                        <ProjectBreadCrumb
                          entity={entity()}
                          onClick={props.onProjectClick}
                          collapsed={collapsed()}
                        />
                      </span>
                    );
                  }}
                </Show>

                <Show when={props.referencePropertyIds}>
                  {(ids) => (
                    <EntityReferenceProperties
                      entity={props.entity}
                      propertyIds={ids()}
                      dependencyLoad={props.dependencyLoad}
                      compact={false}
                    />
                  )}
                </Show>
                <EntityRowTags
                  entityId={props.entity.id}
                  entityType={EntityType.TASK}
                  properties={entity().properties}
                  collapse={collapseController.collapser}
                  onFilterByTag={props.onFilterByTag}
                  class="ml-auto"
                />
              </PriorityCollapseOverflowSensor>
            </Entity.Slot>

            <For each={propertyColumns()}>
              {(col) => (
                <Entity.Slot
                  placement={col.id}
                  class="ms-2 flex items-center min-w-0 text-xs ph-no-capture @container/slot @max-[840px]/u-list:justify-center"
                >
                  <ListPropertyValue
                    entityId={props.entity.id}
                    class={col.id === 'dueDate' ? dueDateClass() : undefined}
                    valueText={
                      col.id === 'dueDate' ? dueDatesText() : undefined
                    }
                    editor={col.id === 'dueDate' ? dueDatesEditor : undefined}
                    property={
                      propertyMap().get(col.defId) ?? buildStubProperty(col)
                    }
                    onFilterByEntity={propertyFilter(col.id)}
                  />
                </Entity.Slot>
              )}
            </For>

            <Entity.Slot
              placement="timestamp"
              class="task-updated-cell ms-2 whitespace-nowrap text-xs text-right text-ink-extra-muted font-light"
            >
              <Show when={!props.hasNotifications}>
                <Entity.Timestamp entity={props.entity} />
              </Show>
            </Entity.Slot>

            <Entity.Slot
              placement="createdBy"
              class="task-creator-cell ms-2 flex items-center justify-end min-w-0 text-xs text-ink-muted ph-no-capture"
            >
              <OwnerLabel
                ownerId={props.entity.ownerId}
                viewerLabel="Me"
                iconOnly
                iconClass="@max-[840px]/u-list:size-5"
              />
            </Entity.Slot>
          </Entity.Layout>
        </Match>
      </Switch>
      <Suspense fallback={null}>
        <Modals />
      </Suspense>
    </PropertiesProvider>
  );
}

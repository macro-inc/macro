import { useRegisterPriorityCollapseItem } from '@app/components/priority-collapse/createPriorityCollapser';
import {
  createPriorityCollapseController,
  PriorityCollapseOverflowSensor,
} from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import { TaskTimerCount } from '@app/features/time-tracking/task-timer-count';
import type { TreeRowRails } from '@app/util/tree';
import {
  Entity,
  isProjectContainedEntity,
  MultiSelectCheckbox,
  ProjectBreadCrumb,
  type TaskEntityWithProperties,
  UnreadIndicator,
} from '@entity';
import { SharedBadgeSmall } from '@entity/components/Badges';
import { NarrowLayout } from '@entity/composed/list-entity/narrow-layout';
import type { LayoutProps } from '@entity/composed/list-entity/shared';
import { soupPropertyToProperty } from '@entity/extractors-property';
import { EntityReferenceProperties } from '@entity/extractors-property/entity-reference-properties';
import { TaskPropertyControl } from '@entity/extractors-property/task-property-control';
import { Modals } from '@property/component/modal';
import {
  PropertiesProvider,
  type PropertySaveHandler,
} from '@property/context/PropertiesContext';
import type { TaskDependencyLoad } from '@property/context/task-dependency-load';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { EntityRowTags } from '@property/tags';
import type { Property, PropertyApiValues } from '@property/types';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { Key } from '@solid-primitives/keyed';
import type { TreeRailGeometry } from '@ui';
import { cn } from '@ui/utils/classname';
import {
  type Accessor,
  createMemo,
  Match,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import type { TaskListColumn } from '../../core/task-columns';
import type { DateBucketBoundaries } from '../../core/task-due-date';
import type { TaskDropLine } from '../../core/task-reparent';
import {
  type TaskCellRow,
  TaskColumnCell,
  TaskDueDateValue,
} from './task-column-cells';
import {
  taskContentFlipKey,
  taskDropLineFlipKey,
  taskListGridTemplate,
} from './task-grid-template';
import { TaskTreeLineRails } from './task-tree-lines';

type TaskGridLayoutProps = Omit<LayoutProps, 'entity'> & {
  entity: TaskEntityWithProperties;
  onFilterByTag?: (optionId: string) => void;
  onFilterByAssignee?: (userId: string) => void;
  onFilterByProject?: (projectId: string) => void;
  compact?: boolean;
  calendar: Accessor<DateBucketBoundaries>;
  referencePropertyIds?: readonly string[];
  dependencyLoad?: TaskDependencyLoad;
  /** The list's columns after the title, in order. */
  columns: readonly TaskListColumn[];
  /** A person chose the columns: each takes its width from the list root. */
  tableMode: boolean;
  /**
   * The indent steps before the row's Priority in the tree layout, one per
   * level; none in other layouts.
   */
  treeIndent?: number;
  /** Whether the row's subtasks show; none for a row without subtasks. */
  treeExpanded?: boolean;
  /** The thread lines the row draws in the tree layout. */
  treeRails?: TreeRowRails;
  /** The task ids the row is nested under in the tree, outermost first. */
  treeAncestorIds?: readonly string[];
  /** The part of a drop line the row draws while a task is dragged in the tree. */
  treeDropLine?: TaskDropLine;
  /**
   * The key of the row that holds this layout in the tree layout's FLIP
   * motion. With it the content and the drop line glide sideways when the
   * row's depth changes.
   */
  treeFlipKey?: string;
};

/**
 * Where a tree row's thread lines sit, from the start of a top-level
 * parent's Priority icon and the top of the row. A rail runs down from the
 * centre of a Priority icon. The icon is a 1.5rem round button, centred in
 * the row's 2.5rem first line, 0.125rem below the row's top. Lines stop
 * 0.125rem short of the button they point at, so they stay clear of its
 * hover circle.
 */
const TASK_TREE_RAIL_GEOMETRY: TreeRailGeometry = {
  left: 'calc(0.75rem - var(--channel-rail-width) / 2)',
  step: 'var(--task-tree-step)',
  elbowWidth: 'calc(var(--task-tree-step) - 0.875rem)',
  elbowHeight: '1.375rem',
  startTop: '2.25rem',
};

/**
 * The tree layout's thread lines for one row, from its parents' Priority
 * icons to its own. The box starts at the tree's first indent column, where
 * a top-level task's Priority is. It spans the whole row's height, so the
 * lines of rows that touch join, and it sits outside the content's overflow
 * clip. Its lines open and close branches (`TaskTreeLineRails`).
 */
function TaskTreeRails(props: {
  rails: TreeRowRails;
  ancestorIds?: readonly string[];
  taskId: string;
  collapsed: boolean;
}) {
  return (
    <div
      class="task-tree-rails pointer-events-none absolute inset-y-0 isolate w-0"
      aria-hidden="true"
    >
      <TaskTreeLineRails
        rails={props.rails}
        geometry={TASK_TREE_RAIL_GEOMETRY}
        ancestorIds={props.ancestorIds}
        taskId={props.taskId}
        collapsed={props.collapsed}
      />
    </div>
  );
}

/**
 * The tree layout's first indent column: a top-level task's Priority is in
 * it, and each level's is one column further. A drag reads from it where
 * the columns start and how wide one is. It also holds the row's part of a
 * drop line: a vertical line before the dragged task's Priority, gray while
 * a drop changes nothing and the accent color when it moves the task. The
 * line runs down the task's row and the rows under it. The box starts and
 * spans as the thread lines' box does, so the parts on rows that touch join.
 */
function TaskTreeDropColumn(props: { line?: TaskDropLine; flipKey?: string }) {
  return (
    <div
      class="task-tree-drop-column pointer-events-none absolute inset-y-0 w-(--task-tree-step)"
      aria-hidden="true"
      data-task-tree-column
    >
      <Show when={props.line}>
        {(line) => (
          <div
            class={cn(
              'absolute inset-y-0 w-0.5',
              line().kind === 'moves' ? 'bg-accent' : 'bg-ink-placeholder',
              line().starts && 'top-1 rounded-t-full',
              line().ends && 'bottom-1 rounded-b-full'
            )}
            style={{
              left: `calc(${line().depth} * var(--task-tree-step) - 0.25rem)`,
            }}
            data-task-drop-line={line().kind}
            data-flip-key={
              props.flipKey === undefined
                ? undefined
                : taskDropLineFlipKey(props.flipKey)
            }
          />
        )}
      </Show>
    </div>
  );
}

export function TaskGridLayout(props: TaskGridLayoutProps) {
  // The Tags column shows the task's tags, so the title's own give way.
  const tagsInColumn = () => props.columns.some(({ id }) => id === 'tags');
  // The Parent task column names the parent, so the title's own pill (and the
  // detached-parent one in the tree) shows only while the column is hidden.
  const parentInColumn = () =>
    props.columns.some(({ id }) => id === 'parentTask');
  const titleReferenceIds = () =>
    parentInColumn()
      ? props.referencePropertyIds?.filter(
          (id) => id !== SYSTEM_PROPERTY_IDS.PARENT_TASK
        )
      : props.referencePropertyIds;
  const entity = () => props.entity;
  const contentFlipKey = () =>
    props.treeFlipKey === undefined
      ? undefined
      : taskContentFlipKey(props.treeFlipKey);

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

  const startDateEnabled = useStartDateEnabled();
  // Getters, so a cell reads the row's current values.
  const row: TaskCellRow = {
    get entity() {
      return props.entity;
    },
    get properties() {
      return propertyMap();
    },
    get calendar() {
      return props.calendar();
    },
    get startDateEnabled() {
      return startDateEnabled();
    },
    get hasNotifications() {
      return props.hasNotifications;
    },
    get onFilterByAssignee() {
      return props.onFilterByAssignee;
    },
    get onFilterByProject() {
      return props.onFilterByProject;
    },
    get onFilterByTag() {
      return props.onFilterByTag;
    },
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
              <TaskDueDateValue row={row} />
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
            style={taskListGridTemplate(props.columns, {
              checkbox: !props.hideCheckbox,
              table: props.tableMode,
            })}
          >
            {/* One box for the cells a sideways-scrolling list pins, so a
                row pins one element. It has no box of its own otherwise. */}
            <div class="task-pinned-cells contents">
              <Show when={!props.hideCheckbox}>
                <Entity.Slot
                  placement="indicator"
                  data-column="indicator"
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
                data-column="content"
                ref={collapseController.setRow}
                class={cn(
                  'task-tree-content ph-no-capture min-w-0 font-medium',
                  !props.hideCheckbox && 'ms-2'
                )}
              >
                <Show when={props.treeRails}>
                  {(rails) => (
                    <TaskTreeRails
                      rails={rails()}
                      ancestorIds={props.treeAncestorIds}
                      taskId={props.entity.id}
                      collapsed={props.treeExpanded === false}
                    />
                  )}
                </Show>
                <Show when={props.treeIndent !== undefined}>
                  <TaskTreeDropColumn
                    line={props.treeDropLine}
                    flipKey={props.treeFlipKey}
                  />
                </Show>
                <PriorityCollapseOverflowSensor
                  controller={collapseController}
                  truncateAsLastResort
                  class="w-full min-w-0 overflow-hidden"
                  contentClass="flex min-w-full items-center gap-2"
                >
                  {/* The tree layout indents the row's content from Priority
                    on, and its FLIP motion slides the content sideways when
                    the indent changes. */}
                  <div
                    class="task-tree-indented flex min-w-0 flex-1 items-center gap-2"
                    style={{ '--task-tree-indent': props.treeIndent }}
                    data-flip-key={contentFlipKey()}
                  >
                    <div class="flex shrink-0 items-start gap-1">
                      <TaskPropertyControl
                        entity={props.entity}
                        property="priority"
                      />
                    </div>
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
                      when={
                        isProjectContainedEntity(props.entity) && props.entity
                      }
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

                    <Show
                      when={
                        titleReferenceIds()?.length
                          ? titleReferenceIds()
                          : undefined
                      }
                    >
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
                      class={cn(
                        'ml-auto',
                        tagsInColumn() && 'task-tags-in-column'
                      )}
                    />
                  </div>
                </PriorityCollapseOverflowSensor>
              </Entity.Slot>
            </div>

            {/* Keyed by id: a column that moves keeps its cells, so they glide. */}
            <Key each={props.columns} by={(column) => column.id}>
              {(column) => <TaskColumnCell column={column()} row={row} />}
            </Key>
          </Entity.Layout>
        </Match>
      </Switch>
      <Suspense fallback={null}>
        <Modals />
      </Suspense>
    </PropertiesProvider>
  );
}

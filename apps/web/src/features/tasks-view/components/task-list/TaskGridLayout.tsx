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
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { Modals } from '@property/component/modal';
import {
  PropertiesProvider,
  type PropertySaveHandler,
} from '@property/context/PropertiesContext';
import type { TaskDependencyLoad } from '@property/context/task-dependency-load';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { EntityRowTags } from '@property/tags';
import type { Property, PropertyApiValues } from '@property/types';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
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
  /** The row's depth in the tree layout, 0 at the top; none in other layouts. */
  treeDepth?: number;
  /** Whether the row's subtasks show; none for a row without subtasks. */
  treeExpanded?: boolean;
  onTreeToggle?: () => void;
  /** The thread lines the row draws in the tree layout. */
  treeRails?: TreeRowRails;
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
 * The tree layout's first indent column, at the start of a row's content. A
 * drag reads from it where the columns start and how wide one is. It also
 * holds the row's part of a drop line: a vertical line before the column of
 * the dragged task's depth, gray while a drop changes nothing and the accent
 * color when it moves the task. The line runs down the task's row and the
 * rows under it. Like the thread lines, the box has no `left` and spans the
 * row's whole height, so the parts on rows that touch join.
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
                    hasCaret={props.treeExpanded !== undefined}
                  />
                )}
              </Show>
              <Show when={props.treeDepth !== undefined}>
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
                contentRef={(element) => {
                  const key = contentFlipKey();
                  if (key) element.dataset.flipKey = key;
                }}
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
                {/* Status starts where the indent ends, so its position
                    stands for the content's in the FLIP motion. */}
                <div
                  class="-mr-1 flex shrink-0 items-center touch:-mr-2"
                  data-flip-probe={contentFlipKey()}
                >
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

            <For each={props.columns}>
              {(column) => <TaskColumnCell column={column} row={row} />}
            </For>
          </Entity.Layout>
        </Match>
      </Switch>
      <Suspense fallback={null}>
        <Modals />
      </Suspense>
    </PropertiesProvider>
  );
}

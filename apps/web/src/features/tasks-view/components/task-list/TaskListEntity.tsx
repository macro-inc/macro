import '@entity/composed/ListEntity.css';
import type { TreeRowRails } from '@app/util/tree';
import {
  SwipableRow,
  SwipableRowContext,
} from '@components/app/mobile/SwipableRow';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  createEntityDraggable,
  Entity,
  filterNotDoneNotifications,
  filterValidNotifications,
  isWithNotification,
  type TaskEntityWithProperties,
  unreadFilterFn,
  useIsShared,
} from '@entity';
import {
  type BaseListEntityProps,
  hasSearchContentHits,
  useCharacterCount,
} from '@entity/composed/list-entity/shared';
import type { EntityRowConfig } from '@entity/extractors-notification';
import { EntityReferenceProperties } from '@entity/extractors-property/entity-reference-properties';
import type { TaskDependencyLoad } from '@property/context/task-dependency-load';
import { enqueueDocumentWakeup, isWakeableDocument } from '@queries/preview';
import {
  getStreamState,
  subscribeToStreamState,
} from '@service-connection/stream-events';
import { mergeRefs } from '@solid-primitives/refs';
import { cn } from '@ui/utils/classname';
import type { Accessor } from 'solid-js';
import {
  createEffect,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
  useContext,
} from 'solid-js';
import type { TaskListColumn } from '../../core/task-columns';
import type { DateBucketBoundaries } from '../../core/task-due-date';
import type { TaskDropLine } from '../../core/task-reparent';
import { TaskGridLayout } from './TaskGridLayout';
import { useTaskParentDrop } from './task-parent-drop';

type TaskListEntityProps = Omit<BaseListEntityProps, 'entity'> & {
  entity: TaskEntityWithProperties;
  calendar: Accessor<DateBucketBoundaries>;
  /** The row's list key, for its focus, selection and drop target. */
  rowId?: string;
  /** The row's element id, for `aria-activedescendant`. */
  id?: string;
  showUnrollNotifications?: boolean;
  /** The list's columns after the title, in order. */
  columns: readonly TaskListColumn[];
  /** A person chose the columns: each takes its width from the list root. */
  tableMode: boolean;
  /** Show a phone row's Project with its other properties. */
  showProject?: boolean;
  referencePropertyIds?: readonly string[];
  dependencyLoad?: TaskDependencyLoad;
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
   * The row's key for the tree layout's FLIP motion (`createFlip`): the row
   * glides to its new place when a drag or a drop moves it.
   */
  flipKey?: string;
  /**
   * The row is a faded copy of a row that a drop moves, where that row will
   * show after the drop. It takes no pointer and is not a row of the list.
   */
  ghost?: boolean;
  /** Called when "filter by tag" is clicked on an entity row tag. */
  onFilterByTag?: (optionId: string) => void;
  /** Called when "Filter by" is clicked in an assignee's hover card. */
  onFilterByAssignee?: (userId: string) => void;
  onFilterByProject?: (projectId: string) => void;
};

function MaybeEntityRow(props: {
  entityId: string;
  children: JSX.Element;
  config?: EntityRowConfig;
}) {
  const ctx = useContext(SwipableRowContext);
  return (
    <Show when={isMobile() && ctx} fallback={props.children}>
      <SwipableRow
        id={props.entityId}
        swipeLeftColor={props.config?.swipeLeftColor}
        swipeLeftRevealedComponent={props.config?.swipeLeftRevealedComponent}
        swipeRightColor={props.config?.swipeRightColor}
        swipeRightRevealedComponent={props.config?.swipeRightRevealedComponent}
      >
        {props.children}
      </SwipableRow>
    </Show>
  );
}

/**
 * Task-specific list entity with leading Priority and Status controls and aligned
 * Project, Assignees, Due date, Updated, and Created by grid columns.
 */
export function TaskListEntity(props: TaskListEntityProps) {
  const unread = () => unreadFilterFn(props.entity);
  const isShared = useIsShared(props.entity);

  createEffect(() => {
    if (!isWakeableDocument(props.entity)) return;

    enqueueDocumentWakeup(props.entity);
  });

  subscribeToStreamState(props.entity.id, props.entity.type);
  const streamState = getStreamState(props.entity.id);

  const hasNotifications = () => {
    if (!isWithNotification(props.entity)) return false;
    return (
      filterNotDoneNotifications(
        filterValidNotifications(props.entity.notifications?.())
      ).length > 0
    );
  };

  const [snippetContainerRef, setSnippetContainerRef] = createSignal<
    HTMLElement | undefined
  >();
  const chars = useCharacterCount(snippetContainerRef);

  const showHitSnippet = () =>
    !props.hideContentHits && hasSearchContentHits(props.entity);

  const showContentHits = () => showHitSnippet();

  const layoutProps = () => ({
    entity: props.entity,
    calendar: props.calendar,
    checked: props.checked,
    hideCheckbox: props.hideCheckbox,
    onChecked: props.onChecked,
    unread: unread(),
    isShared: isShared(),
    hasNotifications: hasNotifications(),
    showHitSnippet: showHitSnippet(),
    streamState: streamState(),
    setSnippetContainerRef,
    chars: chars(),
    onProjectClick: props.onProjectClick,
    columns: props.columns,
    tableMode: props.tableMode,
    showProject: props.showProject,
    referencePropertyIds: props.referencePropertyIds,
    dependencyLoad: props.dependencyLoad,
    onFilterByTag: props.onFilterByTag,
    onFilterByAssignee: props.onFilterByAssignee,
    onFilterByProject: props.onFilterByProject,
  });

  // Only the tree layout provides this: tasks dropped on the row get a new
  // parent, picked by the row and the indent column under the pointer.
  const parentDrop = useTaskParentDrop();
  // A ghost is neither dragged nor dropped on.
  const draggable = props.ghost
    ? undefined
    : createEntityDraggable({
        entity: props.entity,
        splitId: useSplitPanel()?.handle?.id,
      });
  const dropTarget = props.ghost
    ? undefined
    : parentDrop?.target(() => props.rowId);

  /**
   * The indent steps before the row's Priority in the tree layout. The
   * toggle takes the last step. A top-level task without subtasks has no
   * toggle and no indent, so it starts where it does in the list layout.
   *
   * A row also has a tree when the row under it is its subtask. While a task
   * is dragged, that row can be a ghost: the new parent gets its toggle's
   * step before the drop, so the drop does not move it.
   */
  const treeIndent = () => {
    if (props.treeDepth === undefined) return undefined;

    const hasTree =
      props.treeExpanded !== undefined || props.treeRails?.startsRail;
    if (props.treeDepth === 0 && !hasTree) return 0;

    return props.treeDepth + 1;
  };

  /**
   * The fill the row's state gives it, for the cells a sideways-scrolling
   * list pins: they paint it again, over the columns scrolled under them.
   * `hover` fills only under the pointer.
   */
  const fill = () => {
    const highlighted = props.highlighted && !isTouchDevice();
    if (props.checked) return highlighted ? 'selected-highlighted' : 'selected';
    if (highlighted) return 'highlighted';
    return isTouchDevice() ? undefined : 'hover';
  };

  return (
    <Entity.Root
      id={props.id}
      role={props.rowId ? 'row' : undefined}
      aria-selected={props.rowId ? props.checked : undefined}
      aria-level={
        props.rowId && props.treeDepth !== undefined
          ? props.treeDepth + 1
          : undefined
      }
      tabIndex={props.rowId ? -1 : undefined}
      entity={props.entity}
      onClick={(e) => {
        if (e.metaKey && props.onChecked) {
          props.onChecked(!props.checked, e.shiftKey);
          return;
        }
        props.onClick?.(e);
      }}
      ref={mergeRefs(props.ref, draggable, dropTarget)}
      aria-hidden={props.ghost}
      data-task-drop-ghost={props.ghost ? props.entity.id : undefined}
      data-flip-key={props.flipKey}
      data-press-surface
      data-fill={fill()}
      class={cn(
        'soup-list-entity @container/entity w-[calc(100%-0.5rem)] mr-1 relative group/narrow group/task-row flex flex-col py-0.5 mobile:py-0 rounded-xl',
        {
          'min-h-10 mx-1': !isMobile(),
          'bg-list-selected': props.checked,
          'bg-list-selected-highlighted':
            props.checked && props.highlighted && !isTouchDevice(),
          'bg-list-highlighted':
            props.highlighted && !props.checked && !isTouchDevice(),
          'hover:bg-list-hover':
            !props.highlighted && !props.checked && !isTouchDevice(),
          'task-drop-ghost pointer-events-none': props.ghost,
        }
      )}
      onMouseMove={props.onMouseMove}
    >
      <Switch>
        <Match when={!isMobile()}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            {/* The tree props are attributes, not part of the spread, so
                each stays a getter and updates on its own. */}
            <TaskGridLayout
              {...layoutProps()}
              treeIndent={treeIndent()}
              treeExpanded={props.treeExpanded}
              onTreeToggle={props.onTreeToggle}
              treeFocused={props.highlighted}
              treeRails={props.treeRails}
              treeDropLine={props.treeDropLine}
              treeFlipKey={props.flipKey}
            />
          </MaybeEntityRow>
        </Match>
        <Match when={true}>
          <MaybeEntityRow
            entityId={props.entity.id}
            config={props.entityRowConfig}
          >
            <TaskGridLayout {...layoutProps()} compact />
            <Show when={props.referencePropertyIds}>
              {(ids) => (
                <div class="px-3 pb-1">
                  <EntityReferenceProperties
                    entity={props.entity}
                    propertyIds={ids()}
                    dependencyLoad={props.dependencyLoad}
                    compact
                  />
                </div>
              )}
            </Show>
          </MaybeEntityRow>
        </Match>
      </Switch>

      <Show when={showContentHits()}>
        <div class="flex gap-2 w-full h-full items-center text-sm px-2 pb-1 -mt-2 min-w-0">
          <div
            class={cn(
              'min-w-0 flex-1 overflow-hidden ml-4 @lg/entity:ml-6',
              treeIndent() !== undefined && 'task-tree-content-hits'
            )}
            style={{ '--task-tree-indent': treeIndent() }}
          >
            <Entity.Search.ContentHits
              entity={props.entity}
              onClick={props.onContentHitClick}
              visibleCount={0}
            />
          </div>
        </div>
      </Show>
    </Entity.Root>
  );
}

import {
  createDroppable,
  type useDragDropContext,
} from '@thisbeyond/solid-dnd';
import { type Accessor, createUniqueId, onCleanup } from 'solid-js';
import { type EntityDragData, isEntityDragData } from '../types/drag';

export type EntityDropTarget = {
  ref: (element: HTMLElement) => void;
  /** How many things the target takes from the drag in progress. */
  count: Accessor<number>;
  /** A drag that the target takes something from is over it. */
  isOver: Accessor<boolean>;
};

export type CreateEntityDropTarget<Target> = (
  target: Accessor<Target>
) => EntityDropTarget;

/** The rule and the drop handler that one kind of drop target shares. */
type EntityDropRule<Target, Accepted> = {
  /** What a drop of this drag on `target` changes; empty when it changes nothing. */
  accepted: (data: EntityDragData, target: Target) => Accepted[];
  /** Runs once per drop that `accepted` gives something for. */
  onDrop: (accepted: Accepted[], target: Target, data: EntityDragData) => void;
};

/** What `useDragDropContext` gives inside the app's DragDropProvider. */
type DragDropContext = NonNullable<ReturnType<typeof useDragDropContext>>;

/**
 * Drop targets for dragged entity rows that share one rule and one drop
 * handler, so a long list costs only a droppable per target. Call the
 * returned function once per target, in the target's component. `name`
 * starts each droppable's id.
 */
export function createEntityDropTargets<Target, Accepted>(
  [state, { onDragEnd }]: DragDropContext,
  name: string,
  rule: EntityDropRule<Target, Accepted>
): CreateEntityDropTarget<Target> {
  const targets = new Map<string | number, Accessor<Target>>();

  onDragEnd(({ draggable, droppable }) => {
    const data = draggable.data;
    const targetOf = droppable ? targets.get(droppable.id) : undefined;
    if (!targetOf || !isEntityDragData(data)) return;
    const target = targetOf();
    const accepted = rule.accepted(data, target);
    if (accepted.length > 0) rule.onDrop(accepted, target, data);
  });

  return (target) => {
    const count = () => {
      const data = state.active.draggable?.data;
      return isEntityDragData(data) ? rule.accepted(data, target()).length : 0;
    };
    const droppableId = `${name}:${createUniqueId()}`;
    const droppable = createDroppable(droppableId, {
      isDropTargetDisabled: () => count() === 0,
    });
    targets.set(droppableId, target);
    onCleanup(() => targets.delete(droppableId));

    return {
      ref: droppable.ref,
      count,
      isOver: () => droppable.isActiveDroppable && count() > 0,
    };
  };
}

import type { DragEvent } from '@thisbeyond/solid-dnd';
import type { Accessor } from 'solid-js';
import type { EntityData } from './entity';

export type EntityDragOperation = 'move' | 'copy';

/** The selection a row belongs to while it is dragged. */
export type EntityDragSelection = {
  /** What the drag carries: the whole selection for a selected row, else the row. */
  entities: Accessor<EntityData[]>;
  /** The list's current selection, whether or not it holds the dragged row. */
  selected: Accessor<EntityData[]>;
  clear: () => void;
};

export type EntityDragData = EntityData & {
  dragType: 'entity';
  operation: Accessor<EntityDragOperation>;
  splitId?: string;
  selection?: EntityDragSelection;
};

export type EntityDragEvent = DragEvent & {
  draggable: {
    data: EntityDragData;
  };
};

/**
 * For a drop that moves the dragged rows: returns the function that clears
 * their selection once the move has succeeded. Call it at the drop, because
 * the moved rows can leave the list before the server answers. The returned
 * function leaves alone a selection the dragged row was not part of, and one
 * that gained rows after the drop.
 */
export function draggedSelectionClearer(data: EntityDragData): () => void {
  const held = new Set(data.selection?.selected().map(({ id }) => id));
  return () => {
    const rowsAdded = data.selection
      ?.selected()
      .some(({ id }) => !held.has(id));
    if (held.has(data.id) && !rowsAdded) data.selection?.clear();
  };
}

const ENTITY_DRAG_TYPES = [
  'channel',
  'channel_message',
  'channel_thread',
  'agent_session',
  'chat',
  'document',
  'email',
  'project',
  'initiative',
  'call',
  'crm_company',
  'crm_contact',
  'routine',
  'calendar_event',
  'database',
  'form',
  'foreign',
] as const satisfies readonly EntityData['type'][];

function isEntityType(value: unknown): value is EntityData['type'] {
  return (
    typeof value === 'string' &&
    ENTITY_DRAG_TYPES.some((entityType) => entityType === value)
  );
}

/** Checks whether data carries the tagged entity payload produced by the soup. */
export function isEntityDragData(data: unknown): data is EntityDragData {
  if (typeof data !== 'object' || data === null) return false;

  return (
    'dragType' in data &&
    data.dragType === 'entity' &&
    'operation' in data &&
    typeof data.operation === 'function' &&
    'id' in data &&
    typeof data.id === 'string' &&
    'name' in data &&
    typeof data.name === 'string' &&
    'ownerId' in data &&
    typeof data.ownerId === 'string' &&
    'type' in data &&
    isEntityType(data.type) &&
    (!('splitId' in data) ||
      data.splitId === undefined ||
      typeof data.splitId === 'string')
  );
}

/** Checks whether a drag event carries the entity payload produced by the soup. */
export function isEntityDragEvent(event: DragEvent): event is EntityDragEvent {
  return isEntityDragData(event.draggable?.data);
}

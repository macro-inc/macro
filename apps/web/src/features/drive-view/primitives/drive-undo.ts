import { type Accessor, createSignal } from 'solid-js';
import {
  type DriveUndoAction,
  type MoveUndoItem,
  popLatestUndoAction,
  pushUndoAction,
  takeUndoActionById,
  type UndoableEntityRef,
} from '../core/drive-undo';

export type DriveMoveUndoOutcome =
  | boolean
  | { failedItems: MoveUndoItem[]; skipped?: boolean };

export type DriveTrashUndoOutcome =
  | boolean
  | { failedItems: UndoableEntityRef[] };

export type DriveRenameUndoOutcome = boolean | 'skipped';

export type DriveUndoExecutors = {
  undoMove: (
    items: readonly MoveUndoItem[],
    destinationFolderId: string | null
  ) => Promise<DriveMoveUndoOutcome>;
  undoTrash: (
    items: readonly UndoableEntityRef[]
  ) => Promise<DriveTrashUndoOutcome>;
  undoRename: (
    entity: UndoableEntityRef,
    previousName: string,
    expectedCurrentName: string
  ) => Promise<DriveRenameUndoOutcome>;
};

export type DriveUndoResult =
  | { status: 'empty' }
  | { status: 'busy' }
  | { status: 'undone'; action: DriveUndoAction }
  | { status: 'skipped'; action: DriveUndoAction }
  | { status: 'failed'; action: DriveUndoAction };

export type DriveUndoManager = {
  canUndo: Accessor<boolean>;
  isUndoing: Accessor<boolean>;
  latest: Accessor<DriveUndoAction | undefined>;
  size: Accessor<number>;
  recordMove: (params: {
    items: MoveUndoItem[];
    destinationFolderId: string | null;
    destinationName: string;
  }) => string;
  recordTrash: (items: UndoableEntityRef[]) => string;
  recordRename: (params: {
    entity: UndoableEntityRef;
    previousName: string;
    nextName: string;
  }) => string;
  undoLatest: () => Promise<DriveUndoResult>;
  undoById: (id: string) => Promise<DriveUndoResult>;
  clear: () => void;
};

let nextUndoSequence = 1;
function createUndoId(): string {
  const id = `drive-undo-${nextUndoSequence}`;
  nextUndoSequence += 1;
  return id;
}

/**
 * Reactive Drive undo manager supporting both toast Undo buttons (`undoById`)
 * and keyboard `Cmd+Z` (`undoLatest`) without double-applying an entry.
 */
export function createDriveUndoManager(
  executors: DriveUndoExecutors
): DriveUndoManager {
  const [stack, setStack] = createSignal<DriveUndoAction[]>([]);
  const [isUndoing, setIsUndoing] = createSignal(false);

  const hasNewerActionForEntity = (
    laterActions: readonly DriveUndoAction[],
    kind: 'move' | 'rename',
    entityId: string
  ): boolean =>
    laterActions.some((entry) => {
      if (entry.kind !== kind) return false;
      if (entry.kind === 'rename') return entry.entity.id === entityId;
      return entry.items.some((item) => item.entity.id === entityId);
    });

  const reinsertAtIndex = (
    current: readonly DriveUndoAction[],
    entry: DriveUndoAction,
    originalIndex: number
  ): DriveUndoAction[] => {
    const clamped = Math.max(0, Math.min(originalIndex, current.length));
    const next = [...current];
    next.splice(clamped, 0, entry);
    return next.slice(-50);
  };

  const executeMoveUndo = async (
    action: Extract<DriveUndoAction, { kind: 'move' }>,
    laterActions: readonly DriveUndoAction[],
    originalIndex: number
  ): Promise<DriveUndoResult> => {
    const eligibleItems = action.items.filter(
      (item) => !hasNewerActionForEntity(laterActions, 'move', item.entity.id)
    );
    if (eligibleItems.length === 0) {
      return { status: 'skipped', action };
    }
    const outcome = await executors.undoMove(
      eligibleItems,
      action.destinationFolderId
    );
    if (typeof outcome === 'boolean') {
      if (!outcome) {
        setStack((current) => reinsertAtIndex(current, action, originalIndex));
        return { status: 'failed', action };
      }
      return { status: 'undone', action };
    }
    if (outcome.skipped && outcome.failedItems.length === 0) {
      return { status: 'skipped', action };
    }
    if (outcome.failedItems.length > 0) {
      const retryAction: DriveUndoAction = {
        ...action,
        items: outcome.failedItems,
      };
      setStack((current) =>
        reinsertAtIndex(current, retryAction, originalIndex)
      );
      return { status: 'failed', action: retryAction };
    }
    return { status: 'undone', action };
  };

  const executeTrashUndo = async (
    action: Extract<DriveUndoAction, { kind: 'trash' }>,
    originalIndex: number
  ): Promise<DriveUndoResult> => {
    const outcome = await executors.undoTrash(action.items);
    if (typeof outcome === 'boolean') {
      if (!outcome) {
        setStack((current) => reinsertAtIndex(current, action, originalIndex));
        return { status: 'failed', action };
      }
      return { status: 'undone', action };
    }
    if (outcome.failedItems.length > 0) {
      const retryAction: DriveUndoAction = {
        ...action,
        items: outcome.failedItems,
      };
      setStack((current) =>
        reinsertAtIndex(current, retryAction, originalIndex)
      );
      return { status: 'failed', action: retryAction };
    }
    return { status: 'undone', action };
  };

  const executeRenameUndo = async (
    action: Extract<DriveUndoAction, { kind: 'rename' }>,
    laterActions: readonly DriveUndoAction[],
    originalIndex: number
  ): Promise<DriveUndoResult> => {
    if (hasNewerActionForEntity(laterActions, 'rename', action.entity.id)) {
      return { status: 'skipped', action };
    }
    const outcome = await executors.undoRename(
      action.entity,
      action.previousName,
      action.nextName
    );
    if (outcome === 'skipped') {
      return { status: 'skipped', action };
    }
    if (!outcome) {
      setStack((current) => reinsertAtIndex(current, action, originalIndex));
      return { status: 'failed', action };
    }
    return { status: 'undone', action };
  };

  const executeUndo = async (
    action: DriveUndoAction,
    laterActions: readonly DriveUndoAction[],
    originalIndex: number
  ): Promise<DriveUndoResult> => {
    setIsUndoing(true);
    try {
      if (action.kind === 'move') {
        return await executeMoveUndo(action, laterActions, originalIndex);
      }
      if (action.kind === 'trash') {
        return await executeTrashUndo(action, originalIndex);
      }
      return await executeRenameUndo(action, laterActions, originalIndex);
    } catch {
      setStack((current) => reinsertAtIndex(current, action, originalIndex));
      return { status: 'failed', action };
    } finally {
      setIsUndoing(false);
    }
  };

  return {
    canUndo: () => stack().length > 0,
    isUndoing,
    latest: () => stack().at(-1),
    size: () => stack().length,

    recordMove: ({ items, destinationFolderId, destinationName }) => {
      const id = createUndoId();
      setStack((current) =>
        pushUndoAction(current, {
          id,
          kind: 'move',
          items,
          destinationFolderId,
          destinationName,
        })
      );
      return id;
    },

    recordTrash: (items) => {
      const id = createUndoId();
      setStack((current) =>
        pushUndoAction(current, { id, kind: 'trash', items })
      );
      return id;
    },

    recordRename: ({ entity, previousName, nextName }) => {
      const id = createUndoId();
      setStack((current) =>
        pushUndoAction(current, {
          id,
          kind: 'rename',
          entity,
          previousName,
          nextName,
        })
      );
      return id;
    },

    undoLatest: async () => {
      if (isUndoing()) return { status: 'busy' };
      const current = stack();
      const { action, rest } = popLatestUndoAction(current);
      if (!action) return { status: 'empty' };
      setStack(rest);
      return executeUndo(action, [], rest.length);
    },

    undoById: async (id) => {
      if (isUndoing()) return { status: 'busy' };
      const current = stack();
      const index = current.findIndex((entry) => entry.id === id);
      const { action, rest } = takeUndoActionById(current, id);
      if (!action) return { status: 'empty' };
      const laterActions = index >= 0 ? current.slice(index + 1) : [];
      setStack(rest);
      return executeUndo(
        action,
        laterActions,
        index >= 0 ? index : rest.length
      );
    },

    clear: () => {
      setStack([]);
    },
  };
}

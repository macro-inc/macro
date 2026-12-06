import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import * as Option from 'effect/Option';
import * as Semaphore from 'effect/Semaphore';
import { type Accessor, createSignal, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import { DriveUndoExecutors, DriveUndoStack } from '../context/drive-services';
import type { DriveWriteError } from '../core/drive-errors';
import {
  type DriveUndoAction,
  type DriveUndoResult,
  hasNewerActionForEntity,
  type MoveUndoItem,
  popLatestUndoAction,
  pushUndoAction,
  reinsertUndoAction,
  takeUndoActionById,
  type UndoableEntityRef,
} from '../core/drive-undo';
import type { DriveRuntime } from './drive-runtime';

export type { DriveUndoResult } from '../core/drive-undo';

/** The Promise face of the undo stack, for views and fixtures. */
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

type MoveAction = Extract<DriveUndoAction, { kind: 'move' }>;
type TrashAction = Extract<DriveUndoAction, { kind: 'trash' }>;
type RenameAction = Extract<DriveUndoAction, { kind: 'rename' }>;

const BUSY: DriveUndoResult = { status: 'busy' };
const EMPTY: DriveUndoResult = { status: 'empty' };

/**
 * Drive's undo history. One undo runs at a time (a second is `busy`), and an
 * action that fails to undo, wholly or for some items, goes back where it
 * was so Undo can try again. The history is a Solid signal, so `canUndo` and
 * `latest` stay reactive; undoing runs the executors in the caller's fiber,
 * under the caller's span.
 */
export const makeDriveUndoStack = Effect.gen(function* () {
  const executors = yield* DriveUndoExecutors;
  const permit = yield* Semaphore.make(1);
  const [stack, setStack] = createSignal<DriveUndoAction[]>([]);
  const [isUndoing, setIsUndoing] = createSignal(false);
  let nextSequence = 1;
  const nextId = () => `drive-undo-${nextSequence++}`;

  const push = (action: DriveUndoAction) =>
    Effect.sync(() => {
      setStack((current) => pushUndoAction(current, action));
      return action.id;
    });

  const reinsert = (action: DriveUndoAction, index: number) =>
    Effect.sync(() => {
      setStack((current) => reinsertUndoAction(current, action, index));
    });

  const failed = (action: DriveUndoAction, index: number) =>
    Effect.as(reinsert(action, index), {
      status: 'failed',
      action,
    } satisfies DriveUndoResult);

  const undoMove = Effect.fnUntraced(function* (
    action: MoveAction,
    later: readonly DriveUndoAction[],
    index: number
  ) {
    const eligible = action.items.filter(
      (item) => !hasNewerActionForEntity(later, 'move', item.entity.id)
    );
    if (eligible.length === 0) {
      return { status: 'skipped', action } satisfies DriveUndoResult;
    }
    const outcome = yield* executors.undoMove(
      eligible,
      action.destinationFolderId
    );
    if (outcome.failedItems.length > 0) {
      return yield* failed({ ...action, items: outcome.failedItems }, index);
    }
    if (outcome.skipped) {
      return { status: 'skipped', action } satisfies DriveUndoResult;
    }
    return { status: 'undone', action } satisfies DriveUndoResult;
  });

  const undoTrash = Effect.fnUntraced(function* (
    action: TrashAction,
    index: number
  ) {
    const outcome = yield* executors.undoTrash(action.items);
    if (outcome.failedItems.length > 0) {
      return yield* failed({ ...action, items: outcome.failedItems }, index);
    }
    return { status: 'undone', action } satisfies DriveUndoResult;
  });

  const undoRename = Effect.fnUntraced(function* (
    action: RenameAction,
    later: readonly DriveUndoAction[]
  ) {
    if (hasNewerActionForEntity(later, 'rename', action.entity.id)) {
      return { status: 'skipped', action } satisfies DriveUndoResult;
    }
    const outcome = yield* executors.undoRename(
      action.entity,
      action.previousName,
      action.nextName
    );
    return { status: outcome, action } satisfies DriveUndoResult;
  });

  const execute = (
    action: DriveUndoAction,
    later: readonly DriveUndoAction[],
    index: number
  ): Effect.Effect<DriveUndoResult> => {
    const undo: Effect.Effect<DriveUndoResult, DriveWriteError> = match(action)
      .with({ kind: 'move' }, (move) => undoMove(move, later, index))
      .with({ kind: 'trash' }, (trash) => undoTrash(trash, index))
      .with({ kind: 'rename' }, (rename) => undoRename(rename, later))
      .exhaustive();
    return undo.pipe(
      // A write that failed outright, or threw, leaves the whole action.
      Effect.catchCause(() => failed(action, index)),
      Effect.ensuring(Effect.sync(() => setIsUndoing(false)))
    );
  };

  /** Takes an action off the history and undoes it, unless one is running. */
  const undoTaken = (
    take: (current: readonly DriveUndoAction[]) =>
      | {
          action: DriveUndoAction;
          rest: DriveUndoAction[];
          later: readonly DriveUndoAction[];
          index: number;
        }
      | undefined
  ): Effect.Effect<DriveUndoResult> =>
    permit
      .withPermitsIfAvailable(1)(
        Effect.suspend(() => {
          const taken = take(untrack(stack));
          if (!taken) return Effect.succeed(EMPTY);
          setStack(taken.rest);
          setIsUndoing(true);
          return execute(taken.action, taken.later, taken.index);
        })
      )
      .pipe(
        Effect.map(Option.getOrElse(() => BUSY)),
        // Its writes may already have reached the server: finish the
        // bookkeeping even when Drive closes meanwhile.
        Effect.uninterruptible
      );

  return DriveUndoStack.of({
    canUndo: () => stack().length > 0,
    isUndoing,
    latest: () => stack().at(-1),
    size: () => stack().length,
    recordMove: ({ items, destinationFolderId, destinationName }) =>
      Effect.suspend(() =>
        push({
          id: nextId(),
          kind: 'move',
          items,
          destinationFolderId,
          destinationName,
        })
      ),
    recordTrash: (items) =>
      Effect.suspend(() => push({ id: nextId(), kind: 'trash', items })),
    recordRename: ({ entity, previousName, nextName }) =>
      Effect.suspend(() =>
        push({ id: nextId(), kind: 'rename', entity, previousName, nextName })
      ),
    undoLatest: undoTaken((current) => {
      const { action, rest } = popLatestUndoAction(current);
      return action
        ? { action, rest, later: [], index: rest.length }
        : undefined;
    }),
    undoById: (id) =>
      undoTaken((current) => {
        const index = current.findIndex((entry) => entry.id === id);
        const { action, rest } = takeUndoActionById(current, id);
        if (!action) return undefined;
        return { action, rest, later: current.slice(index + 1), index };
      }),
    clear: Effect.sync(() => setStack([])),
  });
});

export const DRIVE_UNDO_STACK_LAYER = Layer.effect(
  DriveUndoStack,
  makeDriveUndoStack
);

/** The undo stack of a Drive runtime, as Promises and accessors. */
export function createDriveUndoManager(
  runtime: DriveRuntime<DriveUndoStack>
): DriveUndoManager {
  const stack = runtime.runSync(DriveUndoStack);
  return {
    canUndo: stack.canUndo,
    isUndoing: stack.isUndoing,
    latest: stack.latest,
    size: stack.size,
    recordMove: (params) => runtime.runSync(stack.recordMove(params)),
    recordTrash: (items) => runtime.runSync(stack.recordTrash(items)),
    recordRename: (params) => runtime.runSync(stack.recordRename(params)),
    undoLatest: () => runtime.runOr(stack.undoLatest, EMPTY),
    undoById: (id) => runtime.runOr(stack.undoById(id), EMPTY),
    clear: () => runtime.runSync(stack.clear),
  };
}

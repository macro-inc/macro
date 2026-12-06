import type { EntityData } from '@entity';
import type * as Context from 'effect/Context';
import * as Deferred from 'effect/Deferred';
import * as Effect from 'effect/Effect';
import * as Fiber from 'effect/Fiber';
import * as Layer from 'effect/Layer';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { DriveUndoExecutors, DriveUndoStack } from '../context/drive-services';
import { DriveWriteError } from '../core/drive-errors';
import {
  createDriveActiveSelection,
  createDriveBrowseState,
} from './drive-browse-state';
import { createDriveInlineEdit } from './drive-inline-edit';
import { createDriveRuntime } from './drive-runtime';
import { createDriveUndoManager, DRIVE_UNDO_STACK_LAYER } from './drive-undo';

describe('drive-inline-edit', () => {
  it('ensures only one inline edit is active and guards commits while pending', async () => {
    await createRoot(async (dispose) => {
      const edit = createDriveInlineEdit({ visit: () => undefined });
      expect(edit.isEditing()).toBe(false);

      edit.startRename({
        id: 'd1',
        name: 'Doc.md',
        isFolder: false,
        surface: 'list',
      });
      expect(edit.renaming()?.id).toBe('d1');
      expect(edit.creatingFolder()).toBeUndefined();

      // Starting folder creation supersedes active rename
      edit.startCreateFolder({ parentId: null, surface: 'list' });
      expect(edit.renaming()).toBeUndefined();
      expect(edit.creatingFolder()?.surface).toBe('list');

      // A write that fails keeps the field open for a retry.
      expect(await edit.runCommit(async () => false)).toBe(false);
      expect(edit.isPending()).toBe(false);
      expect(edit.creatingFolder()?.surface).toBe('list');

      let resolveCommit!: (saved: boolean) => void;
      const commitPromise = edit.runCommit(
        () =>
          new Promise<boolean>((resolve) => {
            resolveCommit = resolve;
          })
      );

      expect(edit.isPending()).toBe(true);
      // Ignores edits while commit is in flight
      edit.cancelAll();
      expect(edit.isPending()).toBe(true);
      resolveCommit(true);
      const result = await commitPromise;
      expect(result).toBe(true);
      expect(edit.isPending()).toBe(false);
      expect(edit.isEditing()).toBe(false);

      dispose();
    });
  });

  it('closes a field whose write fails after Drive moved elsewhere', async () => {
    await createRoot(async (dispose) => {
      const [visit, setVisit] = createSignal({});
      const edit = createDriveInlineEdit({ visit });
      edit.startCreateFolder({ parentId: 'a', surface: 'list' });

      let resolveCommit!: (saved: boolean) => void;
      const commitPromise = edit.runCommit(
        () =>
          new Promise<boolean>((resolve) => {
            resolveCommit = resolve;
          })
      );
      setVisit({});
      resolveCommit(false);
      expect(await commitPromise).toBe(false);
      expect(edit.isEditing()).toBe(false);
      dispose();
    });
  });
});

describe('drive-inline-edit, when a write fails', () => {
  it('keeps the field open for another try and rethrows', async () => {
    await createRoot(async (dispose) => {
      const edit = createDriveInlineEdit({ visit: () => undefined });
      edit.startRename({
        id: 'd1',
        name: 'Doc.md',
        isFolder: false,
        surface: 'list',
      });

      await expect(
        edit.runCommit(() => Promise.reject(new Error('down')))
      ).rejects.toThrow('down');
      expect(edit.isPending()).toBe(false);
      expect(edit.renaming()?.id).toBe('d1');

      expect(await edit.runCommit(async () => true)).toBe(true);
      expect(edit.isEditing()).toBe(false);
      dispose();
    });
  });

  it('writes nothing without an open field', async () => {
    await createRoot(async (dispose) => {
      const edit = createDriveInlineEdit({ visit: () => undefined });
      const write = vi.fn(async () => true);
      expect(await edit.runCommit(write)).toBe(false);
      expect(write).not.toHaveBeenCalled();
      dispose();
    });
  });
});

describe('drive-inline-edit, commits started while another change lands', () => {
  it('runs a commit asked for while a field opens, and answers it', async () => {
    await createRoot(async (dispose) => {
      const edit = createDriveInlineEdit({ visit: () => undefined });
      const write = vi.fn(async () => true);
      let commit: Promise<boolean> | undefined;
      // An observer that commits as soon as the field opens: its commit
      // reaches the machine only after the opening is handled.
      createComputed(() => {
        if (edit.renaming() && !commit) commit = edit.runCommit(write);
      });
      edit.startRename({
        id: 'd1',
        name: 'Doc.md',
        isFolder: false,
        surface: 'list',
      });
      expect(write).toHaveBeenCalledOnce();
      expect(await commit).toBe(true);
      expect(edit.isPending()).toBe(false);
      expect(edit.isEditing()).toBe(false);
      dispose();
    });
  });

  it('answers a commit made after its owner went away without writing', async () => {
    const edit = createRoot((dispose) => {
      const created = createDriveInlineEdit({ visit: () => undefined });
      created.startRename({
        id: 'd1',
        name: 'Doc.md',
        isFolder: false,
        surface: 'list',
      });
      dispose();
      return created;
    });
    const write = vi.fn(async () => true);
    expect(await edit.runCommit(write)).toBe(false);
    expect(write).not.toHaveBeenCalled();
  });
});

type Executors = Context.Service.Shape<typeof DriveUndoExecutors>;

const UNDONE: Executors = {
  undoMove: () => Effect.succeed({ failedItems: [], skipped: false }),
  undoTrash: () => Effect.succeed({ failedItems: [] }),
  undoRename: () => Effect.succeed('undone'),
};

function undoLayer(executors: Partial<Executors>) {
  return DRIVE_UNDO_STACK_LAYER.pipe(
    Layer.provide(
      Layer.succeed(DriveUndoExecutors, { ...UNDONE, ...executors })
    )
  );
}

/** Runs a program against a fresh undo stack and the given executors. */
function runUndo<A, E>(
  executors: Partial<Executors>,
  program: Effect.Effect<A, E, DriveUndoStack>
) {
  return Effect.runPromise(program.pipe(Effect.provide(undoLayer(executors))));
}

const doc = (id: string, name = `${id}.md`) => ({
  id,
  type: 'document' as const,
  name,
});

const writeFailed = new DriveWriteError({ operation: 'move' });

describe('drive-undo stack', () => {
  it('undoes by id and latest, and puts back an action whose undo failed', async () => {
    const calls: string[] = [];
    let trashAttempts = 0;
    await runUndo(
      {
        undoMove: (items) =>
          Effect.sync(() => {
            calls.push(`move ${items.map((item) => item.entity.id)}`);
            return { failedItems: [], skipped: false };
          }),
        undoTrash: (items) =>
          Effect.suspend(() => {
            calls.push(`restore ${items.map((item) => item.id)}`);
            trashAttempts += 1;
            return trashAttempts === 1
              ? Effect.fail(new DriveWriteError({ operation: 'restore' }))
              : Effect.succeed({ failedItems: [] });
          }),
        undoRename: (entity, previousName, nextName) =>
          Effect.sync(() => {
            calls.push(`rename ${entity.id} ${nextName} -> ${previousName}`);
            return 'undone' as const;
          }),
      },
      Effect.gen(function* () {
        const stack = yield* DriveUndoStack;
        const moveId = yield* stack.recordMove({
          items: [{ entity: doc('d1', 'Plan.md'), previousProjectId: null }],
          destinationFolderId: 'f1',
          destinationName: 'Specs',
        });
        const trashId = yield* stack.recordTrash([doc('d2', 'Draft.md')]);
        yield* stack.recordRename({
          entity: doc('d3', 'Final.md'),
          previousName: 'WIP.md',
          nextName: 'Final.md',
        });
        expect(stack.size()).toBe(3);

        expect((yield* stack.undoById(trashId)).status).toBe('failed');
        expect(stack.size()).toBe(3);
        expect((yield* stack.undoById(trashId)).status).toBe('undone');
        expect((yield* stack.undoLatest).status).toBe('undone');
        expect((yield* stack.undoById(moveId)).status).toBe('undone');
        expect(stack.canUndo()).toBe(false);
        expect((yield* stack.undoLatest).status).toBe('empty');
      })
    );
    expect(calls).toEqual([
      'restore d2',
      'restore d2',
      'rename d3 Final.md -> WIP.md',
      'move d1',
    ]);
  });

  it('keeps only the items a move undo could not move, and skips a stale rename', async () => {
    const stale = { entity: doc('d2', 'B.md'), previousProjectId: 'f0' };
    await runUndo(
      {
        undoMove: () =>
          Effect.succeed({ failedItems: [stale], skipped: false }),
        undoRename: () => Effect.succeed('skipped'),
      },
      Effect.gen(function* () {
        const stack = yield* DriveUndoStack;
        const moveId = yield* stack.recordMove({
          items: [
            { entity: doc('d1', 'A.md'), previousProjectId: null },
            stale,
          ],
          destinationFolderId: 'f1',
          destinationName: 'Specs',
        });
        const renameId = yield* stack.recordRename({
          entity: doc('d3', 'B.md'),
          previousName: 'A.md',
          nextName: 'B.md',
        });

        expect((yield* stack.undoById(renameId)).status).toBe('skipped');
        expect(stack.size()).toBe(1);
        expect((yield* stack.undoById(moveId)).status).toBe('failed');
        expect(stack.size()).toBe(1);
        const retained = stack.latest();
        expect(retained?.kind === 'move' && retained.items).toEqual([stale]);
      })
    );
  });

  it('skips an older move or rename when a newer one changed the item again', async () => {
    const calls: string[] = [];
    await runUndo(
      {
        undoMove: (items) =>
          Effect.sync(() => {
            calls.push(`move ${items.map((item) => item.entity.id)}`);
            return { failedItems: [], skipped: false };
          }),
        undoRename: (entity) =>
          Effect.sync(() => {
            calls.push(`rename ${entity.id}`);
            return 'undone' as const;
          }),
      },
      Effect.gen(function* () {
        const stack = yield* DriveUndoStack;
        const moveTo = (id: string, from: string, to: string) =>
          stack.recordMove({
            items: [{ entity: doc(id), previousProjectId: from }],
            destinationFolderId: to,
            destinationName: to,
          });
        const firstMoveId = yield* moveTo('d1', 'folder-a', 'folder-b');
        yield* moveTo('d1', 'folder-b', 'folder-c');
        const firstRenameId = yield* stack.recordRename({
          entity: doc('d2', 'B.md'),
          previousName: 'A.md',
          nextName: 'B.md',
        });
        yield* stack.recordRename({
          entity: doc('d2', 'C.md'),
          previousName: 'B.md',
          nextName: 'C.md',
        });

        expect((yield* stack.undoById(firstMoveId)).status).toBe('skipped');
        expect((yield* stack.undoById(firstRenameId)).status).toBe('skipped');
        expect(calls).toEqual([]);

        // Cmd+Z twice on A -> B -> C undoes C -> B, then B -> A.
        yield* moveTo('d9', 'folder-a', 'folder-b');
        yield* moveTo('d9', 'folder-b', 'folder-c');
        expect((yield* stack.undoLatest).status).toBe('undone');
        expect((yield* stack.undoLatest).status).toBe('undone');
        expect(calls).toEqual(['move d9', 'move d9']);
      })
    );
  });

  it('puts a failed out-of-order undo back at its own place, under newer actions', async () => {
    await runUndo(
      { undoMove: () => Effect.fail(writeFailed) },
      Effect.gen(function* () {
        const stack = yield* DriveUndoStack;
        const olderMoveId = yield* stack.recordMove({
          items: [{ entity: doc('d1', 'Old.md'), previousProjectId: null }],
          destinationFolderId: 'f1',
          destinationName: 'Folder 1',
        });
        const newerRenameId = yield* stack.recordRename({
          entity: doc('d2', 'New.md'),
          previousName: 'Before.md',
          nextName: 'New.md',
        });

        expect((yield* stack.undoById(olderMoveId)).status).toBe('failed');
        expect(stack.size()).toBe(2);
        expect(stack.latest()?.id).toBe(newerRenameId);
      })
    );
  });

  it('puts an action back when its executor dies instead of failing', async () => {
    await runUndo(
      { undoTrash: () => Effect.die(new Error('bug')) },
      Effect.gen(function* () {
        const stack = yield* DriveUndoStack;
        yield* stack.recordTrash([doc('d1')]);
        expect((yield* stack.undoLatest).status).toBe('failed');
        expect(stack.size()).toBe(1);
        expect(stack.isUndoing()).toBe(false);
      })
    );
  });

  it('answers busy to a second undo while one runs', async () => {
    const release = Deferred.makeUnsafe<void>();
    await runUndo(
      {
        undoTrash: () =>
          Effect.as(Deferred.await(release), { failedItems: [] }),
      },
      Effect.gen(function* () {
        const stack = yield* DriveUndoStack;
        yield* stack.recordTrash([doc('d1')]);
        yield* stack.recordTrash([doc('d2')]);
        const first = yield* Effect.forkChild(stack.undoLatest);
        yield* Effect.yieldNow;
        expect(stack.isUndoing()).toBe(true);
        expect((yield* stack.undoLatest).status).toBe('busy');
        yield* Deferred.succeed(release, undefined);
        expect((yield* Fiber.join(first)).status).toBe('undone');
        expect(stack.isUndoing()).toBe(false);
        expect(stack.size()).toBe(1);
      })
    );
  });
});

describe('drive-undo manager, the Promise face for views', () => {
  it('finishes an undo that was running when Drive closed, and runs no new one', async () => {
    const release = Deferred.makeUnsafe<void>();
    const restored: string[] = [];
    const { manager, dispose } = createRoot((dispose) => ({
      dispose,
      manager: createDriveUndoManager(
        createDriveRuntime(
          undoLayer({
            undoTrash: (items) =>
              Deferred.await(release).pipe(
                Effect.andThen(() => {
                  restored.push(...items.map((item) => item.id));
                  return Effect.fail(
                    new DriveWriteError({ operation: 'restore' })
                  );
                })
              ),
          })
        )
      ),
    }));
    manager.recordTrash([doc('d1')]);
    manager.recordTrash([doc('d2')]);

    const running = manager.undoLatest();
    expect(manager.isUndoing()).toBe(true);
    dispose();
    Deferred.doneUnsafe(release, Effect.void);

    // The write ran to its end and its failed action went back on the stack.
    expect(await running).toEqual({ status: 'empty' });
    expect(restored).toEqual(['d2']);
    expect(manager.size()).toBe(2);
    expect(manager.isUndoing()).toBe(false);

    expect(await manager.undoLatest()).toEqual({ status: 'empty' });
    expect(restored).toEqual(['d2']);
  });
});

const row = (id: string) => ({
  id,
  entity: { id, type: 'document', name: id } as EntityData,
});

function setup(ids: string[]) {
  return createRoot((dispose) => {
    const [rows, setRows] = createSignal(ids.map(row));
    const [scope, setScope] = createSignal<object>({});
    const browse = createDriveBrowseState({ scope, rows });
    return { browse, setRows, setScope, dispose };
  });
}

describe('createDriveBrowseState', () => {
  it('starts selection, expansion and groups over when the scope changes', () => {
    const view = setup(['a', 'b']);
    view.browse.toggleSelected('a');
    view.browse.toggleExpanded('b');
    view.browse.toggleGroup('shared:team');
    view.browse.setKeyboardNav(true);
    expect(view.browse.selectedIds()).toEqual(['a']);
    expect(view.browse.isGroupExpanded('shared:team')).toBe(false);

    view.setScope({});
    expect(view.browse.hasSelection()).toBe(false);
    expect(view.browse.anchorId()).toBeUndefined();
    expect(view.browse.isExpanded('b')).toBe(false);
    expect(view.browse.isGroupExpanded('shared:team')).toBe(true);
    expect(view.browse.keyboardNav()).toBe(false);
    view.dispose();
  });

  it('keeps its selection and expansion lookups while the keyboard ring toggles', () => {
    const view = setup(['a', 'b']);
    view.browse.toggleSelected('a');
    view.browse.toggleExpanded('b');
    const selected = view.browse.selectedIdSet();
    const expanded = view.browse.expandedIdSet();
    view.browse.setKeyboardNav(true);
    view.browse.setKeyboardNav(false);
    expect(view.browse.selectedIdSet()).toBe(selected);
    expect(view.browse.expandedIdSet()).toBe(expanded);
    view.browse.toggleSelected('b');
    expect(view.browse.selectedIdSet()).not.toBe(selected);
    view.dispose();
  });

  it('focuses the first row until another is focused, and after that row leaves', () => {
    const view = setup(['a', 'b', 'c']);
    expect(view.browse.focusedId()).toBe('a');
    view.browse.focus('c');
    expect(view.browse.focusedId()).toBe('c');

    view.setRows(['a', 'b'].map(row));
    expect(view.browse.focusedId()).toBe('a');
    // A focused row that left keeps focus on the first row when it returns.
    view.setRows(['a', 'b', 'c'].map(row));
    expect(view.browse.focusedId()).toBe('a');
    view.browse.focus('c');
    expect(view.browse.focusedId()).toBe('c');
    // The same holds when nothing reads focus while the row is gone.
    view.setRows(['a', 'b'].map(row));
    view.setRows(['a', 'b', 'c'].map(row));
    expect(view.browse.focusedId()).toBe('a');
    view.setRows([]);
    expect(view.browse.focusedId()).toBeUndefined();
    view.dispose();
  });

  it('adds a range without moving the anchor, and lists selected rows in order', () => {
    const view = setup(['a', 'b', 'c', 'd']);
    view.browse.toggleSelected('d');
    expect(view.browse.selectRange('d', 'b')).toBe(true);
    expect(view.browse.anchorId()).toBe('d');
    expect(view.browse.selectedEntities().map((entity) => entity.id)).toEqual([
      'b',
      'c',
      'd',
    ]);
    expect(view.browse.selectRange('d', 'missing')).toBe(false);

    // A selected row that leaves the screen is not part of the selection.
    view.setRows(['a', 'b'].map(row));
    expect(view.browse.selectedEntities().map((entity) => entity.id)).toEqual([
      'b',
    ]);
    view.dispose();
  });
});

describe('createDriveActiveSelection', () => {
  it('reads the registered view until it unregisters', () => {
    createRoot((dispose) => {
      const active = createDriveActiveSelection();
      expect(active.selectedEntities()).toEqual([]);

      const [entities, setEntities] = createSignal<EntityData[]>([]);
      let cleared = 0;
      const unregister = active.registerSelection({
        entities,
        clear: () => {
          cleared += 1;
        },
      });
      setEntities([row('a').entity]);
      expect(active.selectedEntities().map((entity) => entity.id)).toEqual([
        'a',
      ]);
      active.clearActiveSelection();
      expect(cleared).toBe(1);

      unregister();
      expect(active.selectedEntities()).toEqual([]);
      active.clearActiveSelection();
      expect(cleared).toBe(1);
      dispose();
    });
  });
});

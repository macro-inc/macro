import type { EntityData } from '@entity';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  createDriveActiveSelection,
  createDriveBrowseState,
} from './drive-browse-state';
import { createDriveInlineEdit } from './drive-inline-edit';
import { createDriveUndoManager } from './drive-undo';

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

describe('drive-undo manager', () => {
  it('executes undoById and undoLatest and restores failed actions to the stack', async () => {
    await createRoot(async (dispose) => {
      const undoMove = vi.fn().mockResolvedValue(true);
      const undoTrash = vi
        .fn()
        .mockResolvedValueOnce(false)
        .mockResolvedValueOnce(true);
      const undoRename = vi.fn().mockResolvedValue(true);

      const manager = createDriveUndoManager({
        undoMove,
        undoTrash,
        undoRename,
      });

      const moveId = manager.recordMove({
        items: [
          {
            entity: { id: 'd1', type: 'document', name: 'Plan.md' },
            previousProjectId: null,
          },
        ],
        destinationFolderId: 'f1',
        destinationName: 'Specs',
      });
      const trashId = manager.recordTrash([
        { id: 'd2', type: 'document', name: 'Draft.md' },
      ]);
      manager.recordRename({
        entity: { id: 'd3', type: 'document', name: 'Final.md' },
        previousName: 'WIP.md',
        nextName: 'Final.md',
      });

      expect(manager.size()).toBe(3);

      // Undo middle trash entry: fails first time -> restored onto stack
      const firstTrash = await manager.undoById(trashId);
      expect(firstTrash.status).toBe('failed');
      expect(manager.size()).toBe(3);

      // Retrying succeeds
      const secondTrash = await manager.undoById(trashId);
      expect(secondTrash.status).toBe('undone');
      expect(undoTrash).toHaveBeenCalledTimes(2);

      // Latest is rename
      const latest = await manager.undoLatest();
      expect(latest.status).toBe('undone');
      expect(undoRename).toHaveBeenCalledWith(
        { id: 'd3', type: 'document', name: 'Final.md' },
        'WIP.md',
        'Final.md'
      );

      // Undo remaining move by id
      const moveResult = await manager.undoById(moveId);
      expect(moveResult.status).toBe('undone');
      expect(undoMove).toHaveBeenCalledTimes(1);
      expect(manager.canUndo()).toBe(false);
      expect((await manager.undoLatest()).status).toBe('empty');

      dispose();
    });
  });

  it('retains only failed items on partial move undo and reports skipped stale renames', async () => {
    await createRoot(async (dispose) => {
      const undoMove = vi.fn().mockResolvedValueOnce({
        failedItems: [
          {
            entity: { id: 'd2', type: 'document', name: 'B.md' },
            previousProjectId: 'f0',
          },
        ],
      });
      const undoTrash = vi.fn().mockResolvedValue(true);
      const undoRename = vi.fn().mockResolvedValue('skipped');

      const manager = createDriveUndoManager({
        undoMove,
        undoTrash,
        undoRename,
      });

      const moveId = manager.recordMove({
        items: [
          {
            entity: { id: 'd1', type: 'document', name: 'A.md' },
            previousProjectId: null,
          },
          {
            entity: { id: 'd2', type: 'document', name: 'B.md' },
            previousProjectId: 'f0',
          },
        ],
        destinationFolderId: 'f1',
        destinationName: 'Specs',
      });
      const renameId = manager.recordRename({
        entity: { id: 'd3', type: 'document', name: 'B.md' },
        previousName: 'A.md',
        nextName: 'B.md',
      });

      const skipped = await manager.undoById(renameId);
      expect(skipped.status).toBe('skipped');
      expect(manager.size()).toBe(1);

      const partial = await manager.undoById(moveId);
      expect(partial.status).toBe('failed');
      expect(manager.size()).toBe(1);
      const retained = manager.latest();
      expect(retained?.kind).toBe('move');
      if (retained?.kind === 'move') {
        expect(retained.items).toHaveLength(1);
        expect(retained.items[0].entity.id).toBe('d2');
      }

      dispose();
    });
  });

  it('skips an older out-of-order move or rename toast when a newer change exists for that entity', async () => {
    await createRoot(async (dispose) => {
      const undoMove = vi.fn().mockResolvedValue(true);
      const undoTrash = vi.fn().mockResolvedValue(true);
      const undoRename = vi.fn().mockResolvedValue(true);

      const manager = createDriveUndoManager({
        undoMove,
        undoTrash,
        undoRename,
      });

      const firstMoveId = manager.recordMove({
        items: [
          {
            entity: { id: 'd1', type: 'document', name: 'Doc.md' },
            previousProjectId: 'folder-a',
          },
        ],
        destinationFolderId: 'folder-b',
        destinationName: 'B',
      });
      manager.recordMove({
        items: [
          {
            entity: { id: 'd1', type: 'document', name: 'Doc.md' },
            previousProjectId: 'folder-b',
          },
        ],
        destinationFolderId: 'folder-c',
        destinationName: 'C',
      });

      const firstRenameId = manager.recordRename({
        entity: { id: 'd2', type: 'document', name: 'B.md' },
        previousName: 'A.md',
        nextName: 'B.md',
      });
      manager.recordRename({
        entity: { id: 'd2', type: 'document', name: 'C.md' },
        previousName: 'B.md',
        nextName: 'C.md',
      });

      expect((await manager.undoById(firstMoveId)).status).toBe('skipped');
      expect((await manager.undoById(firstRenameId)).status).toBe('skipped');
      expect(undoMove).not.toHaveBeenCalled();
      expect(undoRename).not.toHaveBeenCalled();

      // Consecutive Cmd+Z undos on A -> B -> C undo C -> B, then B -> A cleanly.
      const seq1 = manager.recordMove({
        items: [
          {
            entity: { id: 'd9', type: 'document', name: 'Spec.md' },
            previousProjectId: 'folder-a',
          },
        ],
        destinationFolderId: 'folder-b',
        destinationName: 'B',
      });
      manager.recordMove({
        items: [
          {
            entity: { id: 'd9', type: 'document', name: 'Spec.md' },
            previousProjectId: 'folder-b',
          },
        ],
        destinationFolderId: 'folder-c',
        destinationName: 'C',
      });
      expect(seq1).toBeTruthy();
      expect((await manager.undoLatest()).status).toBe('undone');
      expect((await manager.undoLatest()).status).toBe('undone');
      expect(undoMove).toHaveBeenCalledTimes(2);

      dispose();
    });
  });

  it('reinserts a failed out-of-order undo at its original index instead of moving it to the top', async () => {
    await createRoot(async (dispose) => {
      const undoMove = vi.fn().mockResolvedValueOnce(false);
      const undoTrash = vi.fn().mockResolvedValue(true);
      const undoRename = vi.fn().mockResolvedValue(true);

      const manager = createDriveUndoManager({
        undoMove,
        undoTrash,
        undoRename,
      });

      const olderMoveId = manager.recordMove({
        items: [
          {
            entity: { id: 'd1', type: 'document', name: 'Old.md' },
            previousProjectId: null,
          },
        ],
        destinationFolderId: 'f1',
        destinationName: 'Folder 1',
      });
      const newerRenameId = manager.recordRename({
        entity: { id: 'd2', type: 'document', name: 'New.md' },
        previousName: 'Before.md',
        nextName: 'New.md',
      });

      const failed = await manager.undoById(olderMoveId);
      expect(failed.status).toBe('failed');
      expect(manager.size()).toBe(2);
      // Newer rename remains on top of the stack for the next Cmd+Z.
      expect(manager.latest()?.id).toBe(newerRenameId);

      dispose();
    });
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

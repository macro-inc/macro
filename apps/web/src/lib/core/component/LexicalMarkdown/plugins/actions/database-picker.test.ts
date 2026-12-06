import { registerRichText } from '@lexical/rich-text';
import {
  $createDocumentCardNode,
  $isDocumentCardNode,
  SupportedNodeTypes,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
  type LexicalEditor,
  REDO_COMMAND,
  UNDO_COMMAND,
} from 'lexical';
import { describe, expect, it, vi } from 'vitest';
import {
  createDatabaseTrashReconciler,
  databasePickerPlugin,
  databasePickerRows,
  registerCreatedDatabaseUndo,
  TRY_INSERT_DATABASE_PICKER_COMMAND,
} from './database-picker';

const DATABASES = [
  { id: 'a', name: 'Roadmap', createdAt: '2026-01-01T00:00:00Z' },
  { id: 'b', name: 'Hiring pipeline', createdAt: '2026-03-01T00:00:00Z' },
  { id: 'c', name: 'Road trips', createdAt: '2026-02-01T00:00:00Z' },
];

const noLocation = () => undefined;

describe('database picker rows', () => {
  it('offers a new database, then existing ones newest first', () => {
    expect(databasePickerRows(DATABASES, '', 5, noLocation)).toEqual([
      { kind: 'new' },
      { kind: 'existing', id: 'b', name: 'Hiring pipeline' },
      { kind: 'existing', id: 'c', name: 'Road trips' },
      { kind: 'existing', id: 'a', name: 'Roadmap' },
    ]);
  });

  it('filters by a case-insensitive substring', () => {
    const rows = databasePickerRows(DATABASES, 'ROAD', 5, noLocation);
    expect(rows.map((row) => row.kind === 'existing' && row.id)).toEqual([
      false,
      'c',
      'a',
    ]);
  });

  it('offers to create the typed name when nothing matches', () => {
    expect(databasePickerRows(DATABASES, '  Budget ', 5, noLocation)).toEqual([
      { kind: 'new', name: 'Budget' },
    ]);
  });

  it('pages past the visible count with Show more', () => {
    const rows = databasePickerRows(DATABASES, '', 2, (database) =>
      database.id === 'b' ? 'Team' : undefined
    );
    expect(rows).toEqual([
      { kind: 'new' },
      { kind: 'existing', id: 'b', name: 'Hiring pipeline', location: 'Team' },
      { kind: 'existing', id: 'c', name: 'Road trips' },
      { kind: 'more' },
    ]);
  });
});

function documentEditor() {
  const editor = createEditor({
    nodes: SupportedNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
  editor.setRootElement(document.createElement('div'));
  registerRichText(editor);
  editor.update(
    () => {
      const text = $createTextNode('Hello');
      $getRoot().append($createParagraphNode().append(text));
      text.select(5, 5);
    },
    { discrete: true }
  );
  return editor;
}

function addCard(editor: LexicalEditor, databaseId: string) {
  editor.update(
    () => {
      $getRoot().append(
        $createDocumentCardNode({
          documentId: databaseId,
          documentName: 'Untitled database',
          blockName: 'database',
        })
      );
    },
    { discrete: true }
  );
}

function removeCards(editor: LexicalEditor) {
  editor.update(
    () => {
      for (const card of $getRoot().getChildren().filter($isDocumentCardNode))
        card.remove();
    },
    { discrete: true }
  );
}

describe('the database picker command', () => {
  it('opens the picker at the caret and reports that it handled the insert', () => {
    const editor = documentEditor();
    const onOpen = vi.fn();
    databasePickerPlugin({ onOpen })(editor);
    const context = { sourceDocumentId: 'doc-1' };
    let handled = false;
    editor.update(
      () => {
        handled = editor.dispatchCommand(
          TRY_INSERT_DATABASE_PICKER_COMMAND,
          context
        );
      },
      { discrete: true }
    );
    expect(handled).toBe(true);
    const [anchor, given] = onOpen.mock.calls[0];
    expect(given).toBe(context);
    expect(anchor.point.offset).toBe(5);
  });

  it('is unhandled without a picker, so the caller falls back', () => {
    const editor = documentEditor();
    expect(
      editor.dispatchCommand(TRY_INSERT_DATABASE_PICKER_COMMAND, undefined)
    ).toBe(false);
  });
});

describe('trashing a created database on undo', () => {
  function tracked() {
    let time = 0;
    const editor = documentEditor();
    const trash = vi.fn();
    const restore = vi.fn();
    const created = registerCreatedDatabaseUndo(editor, {
      trash,
      restore,
      now: () => time,
    });
    return {
      editor,
      trash,
      restore,
      created,
      advance: (ms: number) => {
        time += ms;
      },
    };
  }

  it('trashes when Undo removes the embed and restores when Redo returns it', () => {
    const { editor, trash, restore, created } = tracked();
    addCard(editor, 'db-1');
    created.add('db-1');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor);
    expect(trash).toHaveBeenCalledExactlyOnceWith('db-1');
    editor.dispatchCommand(REDO_COMMAND, undefined);
    addCard(editor, 'db-1');
    expect(restore).toHaveBeenCalledExactlyOnceWith('db-1');
  });

  it('leaves the database alone when the embed is deleted without Undo', () => {
    const { editor, trash, created, advance } = tracked();
    addCard(editor, 'db-1');
    created.add('db-1');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    advance(5000);
    removeCards(editor);
    expect(trash).not.toHaveBeenCalled();
  });

  it('never trashes a database it did not create', () => {
    const { editor, trash } = tracked();
    addCard(editor, 'existing');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor);
    expect(trash).not.toHaveBeenCalled();
  });

  it('ignores a card that changes after a no-op Undo', () => {
    const { editor, trash, created } = tracked();
    addCard(editor, 'db-1');
    created.add('db-1');
    removeCards(editor);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    addCard(editor, 'other');
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database while another embed of it remains', () => {
    const { editor, trash, created } = tracked();
    addCard(editor, 'db-1');
    addCard(editor, 'db-1');
    created.add('db-1');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    editor.update(
      () => {
        $getRoot().getChildren().find($isDocumentCardNode)?.remove();
      },
      { discrete: true }
    );
    expect(trash).not.toHaveBeenCalled();
  });
});

function deferred() {
  let settle!: (done: boolean) => void;
  const promise = new Promise<boolean>((resolve) => {
    settle = resolve;
  });
  return { promise, settle };
}

describe('sending trash and restore for a created database', () => {
  it('restores after the trash it overtook lands, never before', async () => {
    const calls: string[] = [];
    const trashing = deferred();
    const reconciler = createDatabaseTrashReconciler({
      trash: (id) => {
        calls.push(`trash ${id}`);
        return trashing.promise;
      },
      restore: async (id) => {
        calls.push(`restore ${id}`);
        return true;
      },
    });
    const trashed = reconciler.set('db-1', 'trashed');
    const restored = reconciler.set('db-1', 'live');
    expect(calls).toEqual(['trash db-1']);
    trashing.settle(true);
    await Promise.all([trashed, restored]);
    expect(calls).toEqual(['trash db-1', 'restore db-1']);
  });

  it('sends nothing more when the latest request matches the server', async () => {
    const calls: string[] = [];
    const trashing = deferred();
    const reconciler = createDatabaseTrashReconciler({
      trash: (id) => {
        calls.push(`trash ${id}`);
        return trashing.promise;
      },
      restore: async (id) => {
        calls.push(`restore ${id}`);
        return true;
      },
    });
    const first = reconciler.set('db-1', 'trashed');
    const flip = reconciler.set('db-1', 'live');
    const back = reconciler.set('db-1', 'trashed');
    trashing.settle(true);
    await Promise.all([first, flip, back]);
    expect(calls).toEqual(['trash db-1']);
  });

  it('stops after a failure and retries on the next request', async () => {
    let fail = true;
    const trash = vi.fn(async () => !fail);
    const reconciler = createDatabaseTrashReconciler({
      trash,
      restore: async () => true,
    });
    await reconciler.set('db-1', 'trashed');
    fail = false;
    await reconciler.set('db-1', 'trashed');
    expect(trash).toHaveBeenCalledTimes(2);
  });
});

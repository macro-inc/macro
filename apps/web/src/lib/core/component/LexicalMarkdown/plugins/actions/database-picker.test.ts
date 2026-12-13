import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import { registerRichText } from '@lexical/rich-text';
import {
  $createDocumentCardNode,
  $createDocumentMentionNode,
  $isDocumentCardNode,
  COLLABORATION_TAG,
  SupportedNodeTypes,
} from '@macro-inc/lexical-core';
import { $setId } from '@macro-inc/lexical-core/plugins/nodeIdPlugin';
import {
  $createParagraphNode,
  $createTextNode,
  $getNodeByKey,
  $getRoot,
  CAN_REDO_COMMAND,
  CAN_UNDO_COMMAND,
  createEditor,
  HISTORY_MERGE_TAG,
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

  it('offers to create a typed name that only part-matches', () => {
    expect(databasePickerRows(DATABASES, 'Road', 5, noLocation)[0]).toEqual({
      kind: 'new',
      name: 'Road',
    });
  });

  it('offers no second database under a name already taken', () => {
    expect(databasePickerRows(DATABASES, 'roadmap', 5, noLocation)[0]).toEqual({
      kind: 'new',
    });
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

function addCard(
  editor: LexicalEditor,
  databaseId: string,
  tag?: string,
  mentionUuid?: string,
  persistedId?: string
) {
  let key = '';
  editor.update(
    () => {
      const card = $createDocumentCardNode({
        documentId: databaseId,
        documentName: 'Untitled database',
        blockName: 'database',
        mentionUuid,
      });
      if (persistedId) $setId(card, persistedId);
      $getRoot().append(card);
      key = card.getKey();
    },
    { discrete: true, tag }
  );
  return key;
}

function removeCards(editor: LexicalEditor, tag?: string) {
  editor.update(
    () => {
      for (const card of $getRoot().getChildren().filter($isDocumentCardNode))
        card.remove();
    },
    { discrete: true, tag }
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
  function tracked(history: 'lexical' | 'collaborative' = 'lexical') {
    let time = 0;
    const editor = documentEditor();
    // History starts from the document as loaded, so the first edit can be undone.
    if (history === 'lexical')
      registerHistory(
        editor,
        {
          ...createEmptyHistoryState(),
          current: { editor, editorState: editor.getEditorState() },
        },
        0
      );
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

  it('trashes when Undo removes the embed and restores when Redo returns it', async () => {
    const { editor, trash, restore, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1'));
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).toHaveBeenCalledExactlyOnceWith('db-1');
    editor.dispatchCommand(REDO_COMMAND, undefined);
    // Redo commits on the next microtask.
    await Promise.resolve();
    expect(restore).toHaveBeenCalledExactlyOnceWith('db-1');
  });

  it('trashes when a collaborative Undo removes the embed in its next update', () => {
    const { editor, trash, created } = tracked('collaborative');
    created.add('db-1', addCard(editor, 'db-1'));
    editor.dispatchCommand(CAN_UNDO_COMMAND, true);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).toHaveBeenCalledExactlyOnceWith('db-1');
  });

  it('leaves the database alone when the embed is deleted without Undo', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1'));
    removeCards(editor);
    expect(trash).not.toHaveBeenCalled();
  });

  it('ignores a collaborator removing the embed after an Undo of something else', async () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1'));
    editor.update(
      () =>
        $getRoot().append($createParagraphNode().append($createTextNode('x'))),
      { discrete: true }
    );
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    // The Undo commits on the next microtask; the collaborator's update comes later.
    await Promise.resolve();
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).not.toHaveBeenCalled();
  });

  it('ignores a collaborator removing the embed after an Undo with nothing to undo', () => {
    const { editor, trash, created } = tracked('collaborative');
    created.add('db-1', addCard(editor, 'db-1'));
    editor.dispatchCommand(CAN_UNDO_COMMAND, false);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).not.toHaveBeenCalled();
  });

  it('ignores a step whose update never arrived in time', () => {
    const { editor, trash, created, advance } = tracked('collaborative');
    created.add('db-1', addCard(editor, 'db-1'));
    editor.dispatchCommand(CAN_UNDO_COMMAND, true);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    advance(5000);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).not.toHaveBeenCalled();
  });

  it('never trashes a database it did not create', () => {
    const { editor, trash } = tracked();
    addCard(editor, 'existing');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database while another embed of it remains', () => {
    const { editor, trash, created } = tracked();
    addCard(editor, 'db-1');
    created.add('db-1', addCard(editor, 'db-1'));
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database when Undo removes a later embed of it', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1'));
    removeCards(editor);
    // Picked again as an existing database: a new embed, not its creation.
    addCard(editor, 'db-1');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).not.toHaveBeenCalled();
  });

  it('trashes the database when Undo removes a creation card a collaborative Undo brought back', () => {
    const { editor, trash, created } = tracked('collaborative');
    created.add('db-1', addCard(editor, 'db-1', undefined, 'embed-1'));
    removeCards(editor);
    // Undo of the deletion: the CRDT recreates the card under a new key.
    editor.dispatchCommand(CAN_UNDO_COMMAND, true);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    addCard(editor, 'db-1', COLLABORATION_TAG, 'embed-1');
    expect(trash).not.toHaveBeenCalled();
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).toHaveBeenCalledWith('db-1');
  });

  it('keeps the database when collaborative Undo brings back and removes a later embed', () => {
    const { editor, trash, created } = tracked('collaborative');
    created.add('db-1', addCard(editor, 'db-1', undefined, 'embed-1'));
    removeCards(editor);
    addCard(editor, 'db-1', undefined, 'embed-2');
    removeCards(editor);
    editor.dispatchCommand(CAN_UNDO_COMMAND, true);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    addCard(editor, 'db-1', COLLABORATION_TAG, 'embed-2');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database when Undo brings back and removes a later embed', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1'));
    removeCards(editor);
    addCard(editor, 'db-1');
    removeCards(editor);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database when Undo removes a pasted copy of its creation card', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1', undefined, 'embed-1'));
    removeCards(editor);
    // A pasted copy carries the same tracked mention.
    addCard(editor, 'db-1', undefined, 'embed-1');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database when Undo removes a pasted copy again after Redo', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1', undefined, 'embed-1'));
    removeCards(editor);
    addCard(editor, 'db-1', undefined, 'embed-1');
    const cardCount = () =>
      editor.read(
        () => $getRoot().getChildren().filter($isDocumentCardNode).length
      );
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(cardCount()).toBe(0);
    editor.dispatchCommand(REDO_COMMAND, undefined);
    expect(cardCount()).toBe(1);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps tracking a creation card that a nearby edit updated', () => {
    const { editor, trash, created } = tracked();
    const key = addCard(editor, 'db-1', undefined, 'embed-1');
    created.add('db-1', key);
    editor.update(
      () => {
        $getNodeByKey(key)?.getWritable();
      },
      { discrete: true, tag: HISTORY_MERGE_TAG }
    );
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).toHaveBeenCalledWith('db-1');
  });

  it('keeps the database when Undo removes a pasted copy a nearby edit updated', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1', undefined, 'embed-1'));
    removeCards(editor);
    const copy = addCard(editor, 'db-1', undefined, 'embed-1');
    editor.update(
      () => {
        $getNodeByKey(copy)?.getWritable();
      },
      { discrete: true, tag: HISTORY_MERGE_TAG }
    );
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
    expect(trash).not.toHaveBeenCalled();
  });

  it('keeps the database when collaborative Redo brings back a pasted copy that Undo removes', () => {
    const { editor, trash, created } = tracked('collaborative');
    created.add(
      'db-1',
      addCard(editor, 'db-1', undefined, 'embed-1', 'card-1')
    );
    removeCards(editor);
    // A paste gives the copy a fresh persisted id; the CRDT keeps it.
    addCard(editor, 'db-1', undefined, 'embed-1', 'card-2');
    editor.dispatchCommand(CAN_UNDO_COMMAND, true);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    editor.dispatchCommand(CAN_REDO_COMMAND, true);
    editor.dispatchCommand(REDO_COMMAND, undefined);
    addCard(editor, 'db-1', COLLABORATION_TAG, 'embed-1', 'card-2');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).not.toHaveBeenCalled();
  });

  it('knows a creation card collaborative Undo brought back by its persisted id', () => {
    const { editor, trash, created } = tracked('collaborative');
    created.add(
      'db-1',
      addCard(editor, 'db-1', undefined, undefined, 'card-1')
    );
    removeCards(editor);
    editor.dispatchCommand(CAN_UNDO_COMMAND, true);
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    addCard(editor, 'db-1', COLLABORATION_TAG, undefined, 'card-1');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    removeCards(editor, COLLABORATION_TAG);
    expect(trash).toHaveBeenCalledWith('db-1');
  });

  it('keeps the database when Undo of an expand leaves its mention', () => {
    const { editor, trash, created } = tracked();
    created.add('db-1', addCard(editor, 'db-1'));
    const swap = (to: 'mention' | 'card') =>
      editor.update(
        () => {
          const [current] = $getRoot().getChildren().slice(-1);
          const props = {
            documentId: 'db-1',
            documentName: 'Untitled database',
            blockName: 'database' as const,
          };
          current.replace(
            to === 'card'
              ? $createDocumentCardNode(props)
              : $createParagraphNode().append($createDocumentMentionNode(props))
          );
        },
        { discrete: true }
      );
    swap('mention');
    swap('card');
    editor.dispatchCommand(UNDO_COMMAND, undefined);
    expect(
      editor.read(() => $getRoot().getChildren().filter($isDocumentCardNode))
    ).toHaveLength(0);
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

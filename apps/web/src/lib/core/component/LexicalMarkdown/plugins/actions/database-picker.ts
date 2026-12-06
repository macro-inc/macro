import { mergeRegister } from '@lexical/utils';
import { $isDocumentCardNode, DocumentCardNode } from '@macro-inc/lexical-core';
import {
  $getNodeByKey,
  COMMAND_PRIORITY_CRITICAL,
  COMMAND_PRIORITY_NORMAL,
  createCommand,
  type LexicalCommand,
  type LexicalEditor,
  type NodeKey,
  REDO_COMMAND,
  UNDO_COMMAND,
} from 'lexical';
import {
  $capturePendingEmbedAnchor,
  type PendingEmbedAnchor,
} from './pending-embed';
import type { ActionContext } from './types';

/**
 * Opens the database picker over a pending embed at the caret. Handled by
 * FloatingDatabasePicker when mounted; dispatchers fall back to creating a
 * database directly when this returns false.
 */
export const TRY_INSERT_DATABASE_PICKER_COMMAND: LexicalCommand<
  ActionContext | undefined
> = createCommand('TRY_INSERT_DATABASE_PICKER_COMMAND');

export function databasePickerPlugin(props: {
  onOpen: (anchor: PendingEmbedAnchor, context?: ActionContext) => void;
}) {
  return (editor: LexicalEditor) =>
    editor.registerCommand(
      TRY_INSERT_DATABASE_PICKER_COMMAND,
      (context) => {
        const anchor = $capturePendingEmbedAnchor();
        if (!anchor) return false;
        props.onOpen(anchor, context);
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    );
}

export type DatabasePickerRow =
  | { kind: 'new'; name?: string }
  | { kind: 'existing'; id: string; name: string; location?: string }
  | { kind: 'more' };

export type PickableDatabase = {
  id: string;
  name: string;
  createdAt: string;
  projectId?: string | null;
};

/**
 * The rows for `query`: a create row, then up to `visible` matching
 * databases, newest first, then Show more while more match.
 */
export function databasePickerRows(
  databases: readonly PickableDatabase[],
  query: string,
  visible: number,
  locationOf: (database: PickableDatabase) => string | undefined
): DatabasePickerRow[] {
  const needle = query.trim().toLocaleLowerCase();
  const matches = databases
    .filter((database) => database.name.toLocaleLowerCase().includes(needle))
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  const name = query.trim();
  const rows: DatabasePickerRow[] = [
    matches.length === 0 && name ? { kind: 'new', name } : { kind: 'new' },
    ...matches.slice(0, visible).map(
      (database): DatabasePickerRow => ({
        kind: 'existing',
        id: database.id,
        name: database.name,
        location: locationOf(database),
      })
    ),
  ];
  if (matches.length > visible) rows.push({ kind: 'more' });
  return rows;
}

/** How long after Undo or Redo a card's removal or return counts as that step. */
const HISTORY_STEP_WINDOW_MS = 1000;

type HistoryStep = { kind: 'undo' | 'redo'; at: number };

/**
 * Moves a database this editor created to the trash when Undo removes its
 * embed, and takes it back out when Redo restores the embed. Deleting the
 * embed any other way leaves the database alone.
 *
 * Collaborative documents undo through their CRDT, whose updates carry no
 * history tag, so a step is recognised by the Undo or Redo command that ran
 * just before the cards changed. Only the cards a change removed or added
 * count: a later unrelated change in the window trashes nothing.
 */
export function registerCreatedDatabaseUndo(
  editor: LexicalEditor,
  effects: {
    trash: (databaseId: string) => void;
    restore: (databaseId: string) => void;
    now?: () => number;
  }
) {
  const now = effects.now ?? Date.now;
  const created = new Set<string>();
  const trashed = new Set<string>();
  const cards = new Map<NodeKey, string>();
  let step: HistoryStep | undefined;

  const markStep = (kind: HistoryStep['kind']) => {
    step = { kind, at: now() };
    return false;
  };

  const settle = (removed: Set<string>, added: Set<string>) => {
    if (!step || now() - step.at > HISTORY_STEP_WINDOW_MS) return;
    const present = new Set(cards.values());
    if (step.kind === 'undo') {
      for (const databaseId of removed) {
        if (!created.has(databaseId) || present.has(databaseId)) continue;
        if (trashed.has(databaseId)) continue;
        trashed.add(databaseId);
        effects.trash(databaseId);
      }
      return;
    }
    for (const databaseId of added) {
      if (!created.has(databaseId) || !trashed.has(databaseId)) continue;
      trashed.delete(databaseId);
      effects.restore(databaseId);
    }
  };

  const dispose = mergeRegister(
    editor.registerCommand(
      UNDO_COMMAND,
      () => markStep('undo'),
      COMMAND_PRIORITY_CRITICAL
    ),
    editor.registerCommand(
      REDO_COMMAND,
      () => markStep('redo'),
      COMMAND_PRIORITY_CRITICAL
    ),
    editor.registerMutationListener(
      DocumentCardNode,
      (mutations) => {
        const removed = new Set<string>();
        const added = new Set<string>();
        editor.getEditorState().read(() => {
          for (const [key, mutation] of mutations) {
            const before = cards.get(key);
            const node = $getNodeByKey(key);
            const after =
              mutation !== 'destroyed' &&
              $isDocumentCardNode(node) &&
              node.getBlockName() === 'database'
                ? node.getDocumentId()
                : undefined;
            if (before === after) continue;
            if (before) {
              cards.delete(key);
              removed.add(before);
            }
            if (after) {
              cards.set(key, after);
              added.add(after);
            }
          }
        });
        settle(removed, added);
      },
      { skipInitialization: false }
    )
  );

  return {
    /** Marks `databaseId` as created by this editor, after its embed went in. */
    add: (databaseId: string) => created.add(databaseId),
    dispose,
  };
}

export type DatabaseTrashState = 'live' | 'trashed';

/**
 * Sends trash and restore for each database one at a time, always towards the
 * state asked for last, so a quick Undo then Redo cannot land out of order.
 * An effect answers false when it failed; the database then stays as it was
 * until the next request.
 */
export function createDatabaseTrashReconciler(effects: {
  trash: (databaseId: string) => Promise<boolean>;
  restore: (databaseId: string) => Promise<boolean>;
}) {
  const wanted = new Map<string, DatabaseTrashState>();
  const applied = new Map<string, DatabaseTrashState>();
  const running = new Set<string>();

  const converge = async (databaseId: string): Promise<void> => {
    const want = wanted.get(databaseId) ?? 'live';
    if (want === (applied.get(databaseId) ?? 'live')) return;
    const done =
      want === 'trashed'
        ? await effects.trash(databaseId)
        : await effects.restore(databaseId);
    if (!done) return;
    applied.set(databaseId, want);
    await converge(databaseId);
  };

  return {
    set: async (databaseId: string, state: DatabaseTrashState) => {
      wanted.set(databaseId, state);
      if (running.has(databaseId)) return;
      running.add(databaseId);
      try {
        await converge(databaseId);
      } finally {
        running.delete(databaseId);
      }
    },
  };
}

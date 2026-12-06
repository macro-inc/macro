import { createLatestValueSender } from '@core/util/latestValueSender';
import { $dfs, mergeRegister } from '@lexical/utils';
import {
  $isDocumentCardNode,
  $isDocumentMentionNode,
  COLLABORATION_TAG,
  DocumentCardNode,
} from '@macro-inc/lexical-core';
import {
  $getNodeByKey,
  CAN_REDO_COMMAND,
  CAN_UNDO_COMMAND,
  COMMAND_PRIORITY_CRITICAL,
  COMMAND_PRIORITY_NORMAL,
  createCommand,
  type EditorState,
  HISTORIC_TAG,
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

/** How long an applied Undo or Redo may take to reach the editor. */
const HISTORY_STEP_WINDOW_MS = 1000;

type HistoryStep = { kind: 'undo' | 'redo'; at: number };

/** Whether `next` holds any node `prev` does not: an update that wrote nothing keeps every node. */
function changedNodes(prev: EditorState, next: EditorState) {
  if (prev._nodeMap.size !== next._nodeMap.size) return true;
  for (const [key, node] of next._nodeMap)
    if (prev._nodeMap.get(key) !== node) return true;
  return false;
}

/** Tags of the update that applies an Undo or Redo, local or collaborative. */
const $isHistoryUpdate = (tags: ReadonlySet<string>) =>
  tags.has(HISTORIC_TAG) || tags.has(COLLABORATION_TAG);

/**
 * Moves a database this editor created to the trash when Undo removes its
 * embed, and takes it back out when Redo restores the embed. Deleting the
 * embed any other way leaves the database alone.
 *
 * A step counts only when the history had something to undo or redo, and only
 * for the first history update after it: Lexical history tags that update
 * `historic`, a collaborative document applies it as its next CRDT update.
 * Only the cards that update removed or added count, and Undo only for the
 * card the picker inserted (or one Redo brought back): a later embed of the
 * same database is not its creation.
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
  /** Cards that hold a creation: the picker's own, and those Redo restored. */
  const creations = new Set<NodeKey>();
  const trashed = new Set<string>();
  /** Created databases whose creation card was removed some other way than Undo. */
  const detached = new Set<string>();
  const cards = new Map<NodeKey, string>();
  let step: HistoryStep | undefined;
  let canUndo = false;
  let canRedo = false;

  const markStep = (kind: HistoryStep['kind']) => {
    const possible = kind === 'undo' ? canUndo : canRedo;
    step = possible ? { kind, at: now() } : undefined;
    return false;
  };

  /** Whether a card or a collapsed mention still points at the database. */
  const isReferenced = (databaseId: string) =>
    editor
      .getEditorState()
      .read(() =>
        $dfs().some(
          ({ node }) =>
            ($isDocumentCardNode(node) || $isDocumentMentionNode(node)) &&
            node.getBlockName() === 'database' &&
            node.getDocumentId() === databaseId
        )
      );

  const settle = (
    removed: Map<NodeKey, string>,
    added: Map<NodeKey, string>
  ) => {
    if (!step || now() - step.at > HISTORY_STEP_WINDOW_MS) return;
    if (step.kind === 'undo') {
      for (const [key, databaseId] of removed) {
        if (!creations.has(key) || trashed.has(databaseId)) continue;
        if (isReferenced(databaseId)) continue;
        trashed.add(databaseId);
        effects.trash(databaseId);
      }
      return;
    }
    for (const [key, databaseId] of added) {
      if (!created.has(databaseId) || !trashed.has(databaseId)) continue;
      trashed.delete(databaseId);
      creations.add(key);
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
    editor.registerCommand(
      CAN_UNDO_COMMAND,
      (payload) => {
        canUndo = payload;
        return false;
      },
      COMMAND_PRIORITY_CRITICAL
    ),
    editor.registerCommand(
      CAN_REDO_COMMAND,
      (payload) => {
        canRedo = payload;
        return false;
      },
      COMMAND_PRIORITY_CRITICAL
    ),
    editor.registerMutationListener(
      DocumentCardNode,
      (mutations, { updateTags }) => {
        const removed = new Map<NodeKey, string>();
        const added = new Map<NodeKey, string>();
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
              removed.set(key, before);
            }
            if (after) {
              cards.set(key, after);
              added.set(key, after);
            }
          }
        });
        const historic = $isHistoryUpdate(updateTags);
        if (historic) settle(removed, added);
        // A deleted creation card that Undo brings back is the creation again,
        // even when the collaborative history recreates it under a new key.
        for (const [key, databaseId] of removed)
          if (creations.delete(key) && !trashed.has(databaseId))
            detached.add(databaseId);
        for (const [key, databaseId] of added) {
          if (!historic || !detached.delete(databaseId)) continue;
          creations.add(key);
        }
      },
      { skipInitialization: false }
    ),
    // Mutation listeners run before update listeners: the step's own update
    // has settled by now, and nothing after it belongs to the step. Lexical
    // history first commits an unchanged update carrying its tag, so only an
    // update that changed nodes ends the step.
    editor.registerUpdateListener(({ tags, editorState, prevEditorState }) => {
      if (!step || !$isHistoryUpdate(tags)) return;
      if (changedNodes(prevEditorState, editorState)) step = undefined;
    })
  );

  return {
    /** Marks `databaseId` as created by this editor, once its card `cardKey` went in. */
    add: (databaseId: string, cardKey: NodeKey) => {
      created.add(databaseId);
      creations.add(cardKey);
    },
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
  const senders = new Map<
    string,
    ReturnType<typeof createLatestValueSender<DatabaseTrashState>>
  >();
  const senderFor = (databaseId: string) => {
    const known = senders.get(databaseId);
    if (known) return known;
    const sender = createLatestValueSender<DatabaseTrashState>({
      initial: 'live',
      same: (applied, next) => applied === next,
      surface: 'database-picker',
      send: (state) =>
        state === 'trashed'
          ? effects.trash(databaseId)
          : effects.restore(databaseId),
    });
    senders.set(databaseId, sender);
    return sender;
  };
  return {
    set: (databaseId: string, state: DatabaseTrashState) =>
      senderFor(databaseId).send(state),
  };
}

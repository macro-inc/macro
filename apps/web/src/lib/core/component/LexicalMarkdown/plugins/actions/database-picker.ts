import { createLatestValueSender } from '@core/util/latestValueSender';
import { $dfs, mergeRegister } from '@lexical/utils';
import {
  $isDocumentCardNode,
  $isDocumentMentionNode,
  COLLABORATION_TAG,
  DocumentCardNode,
} from '@macro-inc/lexical-core';
import { $getId } from '@macro-inc/lexical-core/plugins/nodeIdPlugin';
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
 * The rows for `query`: a create row (named after `query` unless a
 * database already has that name), then up to `visible` matching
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
  // A typed name creates that database unless one already has the name.
  const taken = matches.some(
    (database) => database.name.toLocaleLowerCase() === needle
  );
  const rows: DatabasePickerRow[] = [
    name && !taken ? { kind: 'new', name } : { kind: 'new' },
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

/** One embed of a database, known across Undo even when its node is recreated. */
type DatabaseEmbed = { databaseId: string; embed: string };

/**
 * An embed's identity: its persisted node id, which both histories keep and a
 * paste replaces; else its tracked mention, which collaborative history keeps;
 * else its node key, which Lexical history keeps. A card keeps the identity it
 * was first seen with. Without a persisted id or tracked mention, a card
 * collaborative Undo recreates is not known again, and its database stays.
 */
const embedIdentity = (
  key: NodeKey,
  persistedId?: string | null,
  mentionUuid?: string
) => {
  if (persistedId) return `id:${persistedId}`;
  return mentionUuid ? `mention:${mentionUuid}` : `node:${key}`;
};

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
 * embed the picker inserted (or one Redo brought back), wherever history puts
 * it back: a later embed of the same database is not its creation.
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
  /** Embeds that hold a creation: the picker's own, and those Redo restored. */
  const creations = new Set<string>();
  const trashed = new Set<string>();
  const cards = new Map<NodeKey, DatabaseEmbed>();
  /** Cards that copy a creation's mention: never the creation. */
  const copies = new Set<NodeKey>();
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

  const settle = (removed: DatabaseEmbed[], added: DatabaseEmbed[]) => {
    if (!step || now() - step.at > HISTORY_STEP_WINDOW_MS) return;
    if (step.kind === 'undo') {
      for (const { embed, databaseId } of removed) {
        if (!creations.has(embed) || trashed.has(databaseId)) continue;
        if (isReferenced(databaseId)) continue;
        trashed.add(databaseId);
        effects.trash(databaseId);
      }
      return;
    }
    for (const { embed, databaseId } of added) {
      if (!created.has(databaseId) || !trashed.has(databaseId)) continue;
      trashed.delete(databaseId);
      creations.add(embed);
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
        const removed: DatabaseEmbed[] = [];
        const added: DatabaseEmbed[] = [];
        const historic = $isHistoryUpdate(updateTags);
        editor.getEditorState().read(() => {
          for (const [key, mutation] of mutations) {
            const before = cards.get(key);
            const node = $getNodeByKey(key);
            const after =
              mutation !== 'destroyed' &&
              $isDocumentCardNode(node) &&
              node.getBlockName() === 'database'
                ? {
                    databaseId: node.getDocumentId(),
                    embed: embedIdentity(
                      key,
                      $getId(node),
                      node.getMentionUuid()
                    ),
                  }
                : undefined;
            // A card keeps its identity through in-place updates. Only history
            // brings a creation back; a pasted copy keeps its mention but is
            // an embed of its own, also when Redo restores it.
            if (after && before?.databaseId === after.databaseId) {
              after.embed = before.embed;
            } else if (
              after &&
              (copies.has(key) || (!historic && creations.has(after.embed)))
            ) {
              copies.add(key);
              after.embed = embedIdentity(key);
            }
            if (
              before?.databaseId === after?.databaseId &&
              before?.embed === after?.embed
            )
              continue;
            if (before) {
              cards.delete(key);
              removed.push(before);
            }
            if (after) {
              cards.set(key, after);
              added.push(after);
            }
          }
        });
        if (historic) settle(removed, added);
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
      creations.add(cards.get(cardKey)?.embed ?? embedIdentity(cardKey));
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

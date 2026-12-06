import type { LexicalEditor, NodeKey } from 'lexical';

/**
 * Where a database card this page just created puts focus when it mounts:
 * its empty title to name it, or its first cell when the name was typed in
 * the picker. Cards a collaborator inserted, and existing databases that were
 * embedded, mount without taking focus.
 */
export type DatabaseMountFocus = 'title' | 'firstCell';

const pending = new WeakMap<LexicalEditor, Map<NodeKey, DatabaseMountFocus>>();

/** Asks the database card `key`, created here, to take focus when it mounts. */
export function focusDatabaseOnMount(
  editor: LexicalEditor,
  key: NodeKey,
  focus: DatabaseMountFocus
): void {
  const keys = pending.get(editor) ?? new Map<NodeKey, DatabaseMountFocus>();
  keys.set(key, focus);
  pending.set(editor, keys);
}

/** Where the card `key` should put focus on mount; answers once at most. */
export function takeDatabaseMountFocus(
  editor: LexicalEditor,
  key: NodeKey
): DatabaseMountFocus | undefined {
  const keys = pending.get(editor);
  const focus = keys?.get(key);
  keys?.delete(key);
  return focus;
}

import type { LexicalEditor, NodeKey } from 'lexical';

/**
 * Date mentions whose picker opens when they mount: ones this page just
 * inserted from the slash menu. A date a collaborator inserted, or one already
 * in the document, mounts with its picker closed.
 */
const pending = new WeakMap<LexicalEditor, Set<NodeKey>>();

/** Asks the date mention `key`, inserted here, to open its picker when it mounts. */
export function openDatePickerOnMount(
  editor: LexicalEditor,
  key: NodeKey
): void {
  const keys = pending.get(editor) ?? new Set<NodeKey>();
  keys.add(key);
  pending.set(editor, keys);
}

/** Whether the date mention `key` should open its picker; true once at most. */
export function takeDatePickerOpen(
  editor: LexicalEditor,
  key: NodeKey
): boolean {
  return pending.get(editor)?.delete(key) ?? false;
}

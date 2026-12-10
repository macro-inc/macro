import type { WALSyncer } from '@macro-inc/collaboration/collab/wal';
import { createCommand, type LexicalEditor } from 'lexical';

/** Resolve after the editor's current state has been synchronized and acknowledged. */
export const FLUSH_COLLABORATION_COMMAND = createCommand<
  (acked: boolean) => void
>('FLUSH_COLLABORATION_COMMAND');

export function flushCollaboration(editor: LexicalEditor): Promise<boolean> {
  return new Promise((resolve) => {
    if (!editor.dispatchCommand(FLUSH_COLLABORATION_COMMAND, resolve))
      resolve(false);
  });
}

/**
 * Writes the editor's state and delivers every queued update, those the write
 * itself queued included. Resolves whether nothing is left undelivered.
 */
export async function deliverEditorState(options: {
  write: () => Promise<void>;
  wal: Pick<WALSyncer<unknown>, 'flushPending' | 'summary'>;
}): Promise<boolean> {
  await options.write();
  // The write queues its update while that update is still being stored, so
  // a plain flush would leave it out and find it undelivered.
  await options.wal.flushPending();
  return (await options.wal.summary()).dirty === 0;
}

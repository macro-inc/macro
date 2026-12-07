import { isRecord } from '@app/lib/split-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { globalRemoveFromSplitHistory } from '@components/app/split-layout/layoutUtils';

/** The thread an entry shows beside Mail's list, where its content is Mail's view. */
function mailThreadId(content: SplitContent): string | undefined {
  const location = content.entryMetadata;
  if (!isRecord(location) || !isRecord(location.route)) return;
  const matches = location.route.matches;
  if (!Array.isArray(matches)) return;
  const leaf: unknown = matches.at(-1);
  if (!isRecord(leaf) || leaf.id !== 'mail-thread' || !isRecord(leaf.params))
    return;
  const { threadId } = leaf.params;
  return typeof threadId === 'string' ? threadId : undefined;
}

/**
 * Drops trashed threads from every split's history, whether open as their own
 * item or beside Mail's list.
 * @returns For when the threads are back (Undo, or a failed Trash): the
 *     browser's Back and Forward reach them again.
 */
export function removeTrashedEmailsFromHistory(
  threadIds: Iterable<string>
): () => void {
  const splitManager = globalSplitManager();
  if (!splitManager) return () => {};

  const ids = new Set(threadIds);
  return globalRemoveFromSplitHistory(splitManager, (content) => {
    if (ids.has(content.id)) return true;
    const threadId = mailThreadId(content);
    return threadId !== undefined && ids.has(threadId);
  });
}

import { isRecord } from '@app/lib/split-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { globalRemoveFromSplitHistory } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';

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
  let released = false;
  const shownThreads = new Set<string>();
  const predicate = (content: SplitContent) => {
    if (ids.has(content.id)) return true;
    const threadId = mailThreadId(content);
    return (
      threadId !== undefined && ids.has(threadId) && !shownThreads.has(threadId)
    );
  };

  const removeAfterNavigation = async () => {
    // Give the caller's leave navigation a chance to start. Removing entries
    // cancels navigation in flight, so wait for it to commit before pruning.
    await Promise.resolve();
    await splitManager.settled();
    if (released) return;

    // Mail follows its list cursor after a debounce. Preserve the shown thread
    // until that follow replaces it, rather than pulling the pane out of Mail.
    for (const split of splitManager.splits()) {
      const threadId = mailThreadId(split.content);
      if (threadId !== undefined) shownThreads.add(threadId);
    }
    globalRemoveFromSplitHistory(splitManager, predicate);
  };
  fireAndForget(removeAfterNavigation(), 'email.trash.history');

  return () => {
    released = true;
    splitManager.releaseHistoryRemoval(predicate);
  };
}

import {
  type ListDetailNavigation,
  useListDetailNavigation,
} from '@app/components/list';
import type {
  EmailThreadCommands,
  EmailThreadListNavigation,
} from '@app/features/email-thread/context/email-thread-context';
import { focusRestoredRow } from '@app/features/next-soup/actions/restore-row-focus';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import { isScopeInActiveBranch } from '@core/hotkey/utils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import type { Accessor } from 'solid-js';
import { useEmailView } from './email-view-context';
import type { EmailDataSourceItem } from './queries/use-email-query';
import { type EmailReaderPane, useEmailReaderPane } from './reader-pane';

/**
 * The reader still has the keyboard, or nothing has taken it and its split
 * is still the active one.
 */
function readerKeepsKeyboard(
  pane: EmailReaderPane,
  splitActive: boolean
): boolean {
  const active = document.activeElement;
  if (!active || active === document.body) return splitActive;
  if (active === document.documentElement) return splitActive;
  return isScopeInActiveBranch(pane.hotkeyScope);
}

/** Keeps thread triage inside the Email view's filtered navigation stack. */
export function useEmailDetailListNavigation(
  threadId: Accessor<string>
): EmailThreadListNavigation &
  Pick<ListDetailNavigation<EntityData>, 'navigate'> & {
    /** Undo of a Trash that closed this thread's view; `undone` settles
     * with its restore, which may be what brings the row back. */
    returnToRow(threadId: string, undone?: Promise<unknown>): void;
  } {
  const {
    source,
    openThread,
    threadShownElsewhere,
    list,
    focusList,
    selectedThread,
  } = useEmailView();
  // Beside the list, the reader steps like the list cursor: the cursor moves
  // with it and each step replaces history instead of adding an entry.
  const pane = useEmailReaderPane();
  const split = useSplitPanel();
  const inPane = pane !== undefined;
  const rowOf = (threadId: string) =>
    source
      .items()
      .find((item) => item.kind === 'entity' && item.entity.id === threadId)
      ?.id;
  const focusRestoredThreadRow = (
    threadId: string,
    undone?: Promise<unknown>,
    stillWanted: () => boolean = () => true
  ) =>
    focusRestoredRow({
      undone,
      listed: () => rowOf(threadId),
      cursor: () => {
        const key = list.focus.key();
        return key === undefined ? undefined : String(key);
      },
      focus: (rowId) => {
        if (!stillWanted()) return;
        list.focus.set(rowId, { reason: 'programmatic', force: true });
        list.selection.setAnchor(rowId);
      },
    });
  // Undo of a done returns after this thread's view has moved on to the next
  // thread, so it goes through the Email view, which outlives both.
  const returnToThread = (entity: EntityData) => {
    if (entity.type !== 'email') return;
    const thread = { id: entity.id, fallbackName: entity.name };
    // The done was made in the thread, so the thread takes the keyboard back,
    // even from the notice's Undo button, unless another split has it now.
    const takeKeyboard = split?.isPanelActive() ?? true;
    const opened = openThread(thread, {
      replace: inPane,
      takeKeyboard,
      keepActive: !takeKeyboard,
    });
    if (!opened) return;
    // As the view does for the thread it opens, once its row is listed.
    fireAndForget(focusRestoredThreadRow(entity.id), 'email-view');
  };
  // The Trash took the thread's view away, so its Undo returns to the list:
  // the list takes the keyboard back, even from the notice's Undo button,
  // unless another split has it now, and its cursor goes back to the row.
  // A thread opened since the Trash keeps the cursor and the keyboard.
  const returnToRow = (restoredId: string, undone?: Promise<unknown>) => {
    if (isTouchDevice() || selectedThread() !== undefined) return;
    if (split?.isPanelActive() ?? true) focusList();
    fireAndForget(
      focusRestoredThreadRow(
        restoredId,
        undone,
        // Also when one opens while the row is coming back.
        () => selectedThread() === undefined
      ),
      'email-view'
    );
  };
  const navigation = useListDetailNavigation<EmailDataSourceItem, EntityData>({
    currentId: threadId,
    source,
    getEntity: (row) => {
      if (row.kind !== 'entity' || row.entity.type !== 'email') return;
      return row.entity;
    },
    getContinuation: (row) =>
      row.kind === 'load-more' ? source.loadMore : undefined,
    open: (entity) => {
      if (entity.type !== 'email') return;
      const thread = { id: entity.id, fallbackName: entity.name };
      if (!pane) {
        openThread(thread, { keepActive: true });
        return;
      }
      const keepsKeyboard = readerKeepsKeyboard(
        pane,
        split?.isPanelActive() ?? true
      );
      const rowId = rowOf(entity.id);
      if (rowId !== undefined) {
        list.focus.set(rowId, { reason: 'programmatic' });
      }
      // The step was taken in the thread, whose view the next one replaces,
      // so the next thread takes the keyboard as a row opened from the list
      // does, unless it went elsewhere while the step waited (a send, a load).
      openThread(thread, {
        replace: true,
        keepActive: true,
        takeKeyboard: keepsKeyboard,
      });
    },
    isHeldElsewhere: (entity) => threadShownElsewhere(entity.id),
    onError: () => toast.failure('Unable to open the next or previous email'),
  });

  return {
    ...navigation,
    returnToRow,
    // A saved reminder hides the thread; navigation follows its old position.
    afterReminderSaved: () => navigation.navigate(1, { fallbackDirection: -1 }),
    markDone: async (
      archiveThread: EmailThreadCommands['archiveThread'],
      requested?: string
    ) => {
      if (requested !== undefined && requested !== threadId()) return false;
      let archived = false;
      await navigation.navigate(1, {
        fallbackDirection: -1,
        beforeOpen: (next, current) => {
          archived = archiveThread({
            navigate: false,
            nextEntityId: next?.id,
            navigateBack:
              current && next ? () => returnToThread(current) : undefined,
          });
          return archived;
        },
      });
      return archived;
    },
  };
}

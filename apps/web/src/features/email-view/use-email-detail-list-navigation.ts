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
  Pick<ListDetailNavigation<EntityData>, 'navigate'> {
  const { source, openThread, threadShownElsewhere, list } = useEmailView();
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
    fireAndForget(
      focusRestoredRow({
        listed: () => rowOf(entity.id),
        cursor: () => {
          const key = list.focus.key();
          return key === undefined ? undefined : String(key);
        },
        // As the view does for the thread it opens, once its row is listed.
        focus: (rowId) => {
          list.focus.set(rowId, { reason: 'programmatic', force: true });
          list.selection.setAnchor(rowId);
        },
      }),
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

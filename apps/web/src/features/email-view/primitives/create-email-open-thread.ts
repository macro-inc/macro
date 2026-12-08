import type { ListFocusOptions, ListKey } from '@app/components/list';
import { debounce } from '@core/util/debounce';
import type { EntityData } from '@entity';
import { onCleanup } from 'solid-js';
import type { OpenEntity } from '../../next-soup/actions/entity-action-context';

const FOLLOW_DELAY_MS = 60;

type EmailOpenThreadOptions = {
  /** The thread the reading pane shows; undefined without a reading pane. */
  shownThreadId: () => string | undefined;
  /** The list row of a thread, while the list shows one. */
  rowIdOf: (threadId: string) => string | undefined;
  list: {
    focus: { set: (key: ListKey, options?: ListFocusOptions) => unknown };
    selection: { setAnchor: (key: ListKey) => void };
  };
  /** Gives the list the keyboard without scrolling it. */
  focusList: () => void;
  /** Opens a thread in the reading pane in place of the one it shows. */
  openInPane: (entity: EntityData) => void;
  closePane: () => void;
};

/**
 * The thread Mail's reading pane shows, as the list's open entity, and the
 * pane following the list's cursor. While a follow is due, or when the shown
 * thread has no row in the list, actions move on from the cursor, as without
 * a reading pane.
 */
export function createEmailOpenThread(options: EmailOpenThreadOptions) {
  let followDue = false;
  let trashFollowDue = false;
  const follow = debounce((entity: EntityData) => {
    followDue = false;
    trashFollowDue = false;
    options.openInPane(entity);
  }, FOLLOW_DELAY_MS);
  const cancelFollow = () => {
    follow.clear();
    followDue = false;
    trashFollowDue = false;
  };
  onCleanup(cancelFollow);
  const followInPane = (entity: EntityData) => {
    followDue = true;
    follow(entity);
  };

  return {
    /** A keyboard move put the cursor on `entity`. */
    followInPane,
    /** A row opens on its own, so the pane no longer follows the cursor. */
    cancelFollow,
    /**
     * An action moved the cursor from the thread `leftId` to `entity`. The
     * pane follows when it showed that thread or was about to follow the
     * cursor, so it never opens a row an action just took away, nor opens
     * again the thread it shows.
     */
    actionMovedCursor: (
      entity: EntityData | undefined,
      leftId: string | undefined
    ) => {
      const shownId = options.shownThreadId();
      const wasFollowing = followDue || leftId === shownId;
      const followsTrash = trashFollowDue;
      cancelFollow();
      if (entity && entity.id !== shownId && wasFollowing) {
        followInPane(entity);
        trashFollowDue = followsTrash;
      }
    },
    trashed: (ids: ReadonlySet<string>, next: EntityData | undefined) => {
      const shownId = options.shownThreadId();
      const followsTrash = trashFollowDue;
      cancelFollow();
      if (!followsTrash && (shownId === undefined || !ids.has(shownId))) return;
      if (next) {
        followInPane(next);
        trashFollowDue = true;
      } else options.closePane();
    },
    restoreRowFocus: (rowId: string) => {
      options.list.focus.set(rowId, { reason: 'programmatic', force: true });
      options.list.selection.setAnchor(rowId);
    },
    openEntity: (): OpenEntity | undefined => {
      if (followDue) return;
      const id = options.shownThreadId();
      if (id === undefined) return;
      const rowId = options.rowIdOf(id);
      if (rowId === undefined) return;
      return {
        id,
        refocus: () => {
          options.list.focus.set(rowId, {
            reason: 'programmatic',
            force: true,
          });
          options.list.selection.setAnchor(rowId);
          options.focusList();
        },
      };
    },
  };
}

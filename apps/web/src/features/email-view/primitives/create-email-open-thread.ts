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
  /** Focuses a row without scrolling the list. */
  focusRow: (rowId: string) => void;
  /** Opens a thread in the reading pane in place of the one it shows. */
  openInPane: (entity: EntityData) => void;
};

/**
 * The thread Mail's reading pane shows, as the list's open entity, and the
 * pane following the keyboard cursor. While a follow is due, or when the
 * shown thread has no row in the list, actions move on from focus, as
 * without a reading pane.
 */
export function createEmailOpenThread(options: EmailOpenThreadOptions) {
  let followDue = false;
  const follow = debounce((entity: EntityData) => {
    followDue = false;
    options.openInPane(entity);
  }, FOLLOW_DELAY_MS);
  const cancelFollow = () => {
    follow.clear();
    followDue = false;
  };
  onCleanup(cancelFollow);

  return {
    /** Opens `entity` in the pane once the cursor settles on it. */
    followInPane: (entity: EntityData) => {
      followDue = true;
      follow(entity);
    },
    cancelFollow,
    openEntity: (): OpenEntity | undefined => {
      if (followDue) return;
      const id = options.shownThreadId();
      if (id === undefined) return;
      const rowId = options.rowIdOf(id);
      if (rowId === undefined) return;
      return { id, refocus: () => options.focusRow(rowId) };
    },
  };
}

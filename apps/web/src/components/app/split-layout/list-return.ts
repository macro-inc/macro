import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { onCleanup, untrack, useContext } from 'solid-js';
import { SplitLayoutContext, SplitPanelContext } from './context';

/** Takes a view from the item it shows back to its list, as its Back does. */
export type ListReturn = () => void | Promise<void>;

/**
 * Each split's way back from an open item to its view's list. A second press
 * on the app rail button (or mobile dock button) of the view a split shows
 * asks the split to take it, so every list view returns the same way.
 */
export type ListReturns = {
  /** `back` answers while the view shows an item; undefined at its list. */
  register: (splitId: string, back: () => ListReturn | undefined) => () => void;
  /** Returns the split's view to its list; false when it already shows it. */
  returnToList: (splitId: string) => boolean;
};

export function createListReturns(): ListReturns {
  // A split shows one view at a time, but a view may nest another shell (or a
  // loading skeleton) that has no list to return to: the newest one that
  // answers wins.
  const registered: { splitId: string; back: () => ListReturn | undefined }[] =
    [];
  return {
    register: (splitId, back) => {
      const entry = { splitId, back };
      registered.push(entry);
      return () => {
        const index = registered.indexOf(entry);
        if (index >= 0) registered.splice(index, 1);
      };
    },
    returnToList: (splitId) => {
      const span = Telemetry.span('navigation.view.return_to_list');
      try {
        const back = untrack(() => {
          for (let index = registered.length - 1; index >= 0; index--) {
            const entry = registered[index];
            if (entry.splitId !== splitId) continue;
            const answer = entry.back();
            if (answer) return answer;
          }
        });
        span.setAttr('view.returned', back !== undefined);
        if (!back) return false;
        fireAndForget(back(), 'return-to-list');
        return true;
      } finally {
        span.end();
      }
    },
  };
}

/**
 * Lets the rail's second press on this view take it back to its list. Pass
 * the view's Back while it shows an item (beside or in place of its list),
 * and undefined at the list. Inline previews and hosts outside a split
 * layout register nothing.
 */
export function useListReturn(back: () => ListReturn | undefined): void {
  const layout = useContext(SplitLayoutContext);
  const panel = useContext(SplitPanelContext);
  if (!layout || !panel || panel.isInlinePreview) return;
  const unregister = layout.manager.listReturns?.register(
    panel.handle.id,
    back
  );
  if (unregister) onCleanup(unregister);
}

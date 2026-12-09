/** A tutorial entry's root: the row, pill or sidebar item with its Dismiss. */
export const TUTORIAL_ENTRY = '[data-tutorial-entry]';
const OPENER = '[aria-haspopup="dialog"]';
const LIST =
  '[role="grid"], [role="treegrid"], [role="listbox"], [role="tree"]';

/**
 * Where the keyboard goes when an entry that holds it is dismissed: the next
 * tutorial in its sidebar group (the one before it after the last), else the
 * list the entry sits beside, else the view around it.
 */
export function keyboardAfterDismiss(entry: Element): HTMLElement | undefined {
  return neighbourTutorial(entry) ?? listBeside(entry) ?? viewAround(entry);
}

function neighbourTutorial(entry: Element): HTMLElement | undefined {
  const group = entry.closest('nav');
  if (!group) return undefined;
  const entries = Array.from(group.querySelectorAll(TUTORIAL_ENTRY));
  const index = entries.indexOf(entry);
  const neighbour = entries[index + 1] ?? entries[index - 1];
  return neighbour?.querySelector<HTMLElement>(OPENER) ?? undefined;
}

/**
 * The nearest list around the entry that takes the keyboard itself: the one a
 * row is pinned above, or the rows under a sidebar item.
 */
function listBeside(entry: Element): HTMLElement | undefined {
  const pane = entry.closest('[data-split-id]');
  for (
    let scope = entry.parentElement;
    scope && scope !== pane?.parentElement;
    scope = scope.parentElement
  ) {
    for (const list of scope.querySelectorAll<HTMLElement>(LIST)) {
      if (list.hasAttribute('tabindex') && list.getClientRects().length > 0)
        return list;
    }
  }
  return undefined;
}

/**
 * The nearest focusable element around an entry with no list beside it, which
 * takes the view's keys: a Soup view (as `restoreSoupFocus` focuses it), or a
 * focusable view root or the pane, whose split scope holds keys such as
 * Calendar's.
 */
function viewAround(entry: Element): HTMLElement | undefined {
  return entry.parentElement?.closest<HTMLElement>('[tabindex]') ?? undefined;
}

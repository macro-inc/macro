/**
 * Puts a list's focus on its first row, and puts it back there when the rows
 * regroup, as Search's Best Matches do while results arrive, only while focus
 * is still on the row it put it on and the keyboard isn't in the list: a row
 * the person arrowed to (even the first) or pointed to keeps the focus.
 */
export function createFirstRowFocus(options: {
  focusedId: () => string | undefined;
  focusFirst: () => void;
  /** Whether the keyboard is in the list, where the person moves the focus. */
  keyboardInList: () => boolean;
}) {
  let placed: string | undefined;
  const focusFirst = () => {
    options.focusFirst();
    placed = options.focusedId();
  };
  return {
    focusFirst,
    regrouped: () => {
      if (options.keyboardInList()) return;
      const focused = options.focusedId();
      if (focused !== undefined && focused !== placed) return;
      focusFirst();
    },
  };
}

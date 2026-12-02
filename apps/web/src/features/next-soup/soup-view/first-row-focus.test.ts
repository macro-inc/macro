import { batch, createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { createFirstRowFocus } from './first-row-focus';

/** A list whose rows, Best Matches and loading are signals, with the focus as
 * the view keeps it. */
function listWithRows(rows: string[]) {
  const [ids, setIds] = createSignal(rows);
  const [featured, setFeatured] = createSignal<string[]>([]);
  const [settled, setSettled] = createSignal(true);
  const [enabled, setEnabled] = createSignal(true);
  // The view's focus is reactive: the person moves it as well as the list.
  const [focused, setFocused] = createSignal<string | undefined>();
  let inList = false;
  const focusFirst = vi.fn(() => {
    setFocused(ids()[0]);
  });
  const focus = createFirstRowFocus({
    focusedId: focused,
    focusFirst,
    keyboardInList: () => inList,
  });
  const dispose = createRoot((dispose) => {
    focus.regroupOn({
      featuredIds: featured,
      firstId: () => ids()[0],
      settled,
      enabled,
    });
    return dispose;
  });
  return {
    focus,
    focusFirst,
    setFeatured,
    setEnabled,
    focused,
    /** A new search: its rows load while the last search's stay on screen. */
    search: () => {
      setSettled(false);
      focus.focusFirst();
    },
    land: (next: string[]) =>
      batch(() => {
        setIds(next);
        setSettled(true);
      }),
    /** Live rows change with nothing loading. */
    setRows: setIds,
    moveTo: (id: string) => {
      inList = true;
      setFocused(id);
    },
    /** The focused row left the list, and the list dropped the focus. */
    dropFocus: () => {
      setFocused(undefined);
    },
    leaveList: () => {
      inList = false;
    },
    dispose,
  };
}

it('keeps a row the person moved to when the rows regroup', () => {
  let focused: string | undefined;
  let first = 'a';
  const focusFirst = vi.fn(() => {
    focused = first;
  });
  const focus = createFirstRowFocus({
    focusedId: () => focused,
    focusFirst,
    keyboardInList: () => false,
  });

  focus.focusFirst();
  expect(focused).toBe('a');

  // Results land before the person moves: the new top row takes focus.
  first = 'b';
  focus.regrouped();
  expect(focused).toBe('b');

  // The person arrows to another row; later results leave it there.
  focused = 'd';
  first = 'c';
  focus.regrouped();
  expect(focused).toBe('d');
  expect(focusFirst).toHaveBeenCalledTimes(2);
});

it('focuses the first row after a regroup when nothing is focused', () => {
  let focused: string | undefined;
  const focus = createFirstRowFocus({
    focusedId: () => focused,
    focusFirst: () => {
      focused = 'a';
    },
    keyboardInList: () => false,
  });
  focus.regrouped();
  expect(focused).toBe('a');
});

it('keeps the first row the person moved to from the field when the rows regroup', () => {
  let focused: string | undefined;
  let first = 'a';
  let inList = false;
  const focus = createFirstRowFocus({
    focusedId: () => focused,
    focusFirst: () => {
      focused = first;
    },
    keyboardInList: () => inList,
  });
  focus.focusFirst();

  // ArrowDown from the field lands on the same first row, in the list.
  inList = true;
  first = 'b';
  focus.regrouped();
  expect(focused).toBe('a');
});

it("puts the focus on a new search's first row once its rows land", () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.search();
  expect(list.focused()).toBe('task-1');
  // Its own rows land, led by another item, with no Best Matches.
  list.land(['event-1', 'event-2', 'task-1']);
  expect(list.focused()).toBe('event-1');
  list.dispose();
});

it('leaves a row the person moved to when a new search lands', () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.search();
  list.moveTo('task-2');
  list.land(['event-1', 'task-2']);
  expect(list.focused()).toBe('task-2');
  // Moved to, then back in the field: that row still keeps the focus.
  list.leaveList();
  list.search();
  list.moveTo('task-2');
  list.leaveList();
  list.land(['event-2', 'task-2']);
  expect(list.focused()).toBe('task-2');
  list.dispose();
});

it('leaves the focus on its item when live rows reorder after they land', () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.search();
  list.land(['task-1', 'task-2']);
  list.setRows(['task-9', 'task-1', 'task-2']);
  expect(list.focused()).toBe('task-1');
  expect(list.focusFirst).toHaveBeenCalledTimes(1);
  list.dispose();
});

it('puts the focus back on the first row when Best Matches change', () => {
  const list = listWithRows(['doc-1', 'doc-2']);
  list.focus.focusFirst();
  list.setRows(['doc-3', 'doc-1']);
  list.setFeatured(['doc-3']);
  expect(list.focused()).toBe('doc-3');
  list.dispose();
});

it('puts nothing back before the view turns its focus effects on', () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.setEnabled(false);
  list.search();
  list.land(['event-1']);
  expect(list.focused()).toBe('task-1');
  list.dispose();
});

it("moves the focus from the last search's first row when the new rows land", () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.search();
  // Enter from the field put the keyboard in the list on the last search's
  // first row while the next search loaded; the new search lists it lower.
  list.moveTo('task-1');
  list.land(['event-1', 'task-1']);
  expect(list.focused()).toBe('event-1');
  list.dispose();
});

it('keeps the first row the person arrowed back to while the new search loaded', () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.search();
  list.moveTo('task-2');
  list.moveTo('task-1');
  list.land(['event-1', 'task-1']);
  expect(list.focused()).toBe('task-1');
  list.dispose();
});

it('focuses the new first row when the focused row left with the last search', () => {
  const list = listWithRows(['task-1', 'task-2']);
  list.search();
  list.moveTo('task-1');
  list.dropFocus();
  list.land(['event-1', 'event-2']);
  expect(list.focused()).toBe('event-1');
  list.dispose();
});

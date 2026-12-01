import { expect, it, vi } from 'vitest';
import { createFirstRowFocus } from './first-row-focus';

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

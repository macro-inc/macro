/**
 * The text colour of a menu option row (Select item, Dropdown row, context-menu
 * row, combobox option): it rests at the muted ink and turns full ink while
 * highlighted (hover, keyboard), selected or checked. An icon that asks for the
 * muted ink follows the row; an icon with another colour keeps it.
 *
 * Merge it with `cn` so a caller's own colour replaces the rest colour. A
 * caller that keeps its colour on highlight says so too:
 * `text-failure-ink data-highlighted:text-failure-ink`.
 *
 * Only `color` eases, at the controls' 120ms, so the highlight background
 * stays instant.
 */
export const MENU_ITEM_DIM =
  'text-ink-muted data-highlighted:text-ink data-selected:text-ink data-checked:text-ink aria-checked:text-ink [&_svg.text-ink-muted]:text-inherit transition-[color] duration-120 ease-out motion-reduce:transition-none';

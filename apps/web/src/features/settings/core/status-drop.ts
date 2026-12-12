import type { StatusCategory } from './status-editor';

export type StatusRowLayout = {
  id: string;
  category: StatusCategory;
  top: number;
  bottom: number;
};

export type StatusCategoryLayout = {
  category: StatusCategory;
  top: number;
  bottom: number;
};

export type StatusDropTarget = {
  category: StatusCategory;
  index: number;
  /** Over another category the row may not join: it holds its place. */
  refused: boolean;
};

/**
 * Where a dragged row lands for a pointer at `y`, measured against the card's
 * layout from before the drag. Over another category the row joins it only
 * when `canChangeCategory`; otherwise it holds its place.
 */
export function statusDropTarget(options: {
  id: string;
  y: number;
  category: StatusCategory;
  canChangeCategory: boolean;
  rows: readonly StatusRowLayout[];
  categories: readonly StatusCategoryLayout[];
}): StatusDropTarget {
  // The nearest group, so the gap between two groups never jumps elsewhere.
  const distance = (category: StatusCategoryLayout) =>
    options.y < category.top
      ? category.top - options.y
      : options.y >= category.bottom
        ? options.y - category.bottom
        : 0;
  const hovered = options.categories.reduce<StatusCategoryLayout | undefined>(
    (nearest, category) =>
      !nearest || distance(category) < distance(nearest) ? category : nearest,
    undefined
  );

  const refused =
    !!hovered &&
    hovered.category !== options.category &&
    !options.canChangeCategory;
  const category = hovered && !refused ? hovered.category : options.category;

  const rows = options.rows.filter(
    (row) => row.category === category && row.id !== options.id
  );
  if (refused) {
    const own = options.rows.filter((row) => row.category === category);
    return {
      category,
      index: own.findIndex((row) => row.id === options.id),
      refused,
    };
  }
  const index = rows.filter(
    (row) => (row.top + row.bottom) / 2 < options.y
  ).length;
  return { category, index, refused };
}

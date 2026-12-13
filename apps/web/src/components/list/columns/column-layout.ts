import { z } from 'zod';
import { moveBeside } from './move-beside';

/** One shown column. `width` is CSS pixels; absent means the column's default. */
export type ColumnLayoutEntry = { id: string; width?: number };

/** The shown columns, left to right. A column that is not listed is hidden. */
export type ColumnLayout = ColumnLayoutEntry[];

/** A column a host offers. Widths are CSS pixels. */
export type ColumnSpec = {
  id: string;
  label: string;
  defaultWidth: number;
  minWidth: number;
  /** The widest a person can make the column; unset is 960. */
  maxWidth?: number;
};

/** A column to draw. `sized` is false while it has its default width. */
export type ResolvedColumn<Spec extends ColumnSpec = ColumnSpec> = {
  spec: Spec;
  width: number;
  sized: boolean;
};

/** Column widths by column id, in CSS pixels. */
export type ColumnWidths = Readonly<Record<string, number>>;

const MAX_COLUMNS = 40;
const MIN_WIDTH = 32;
const MAX_WIDTH = 960;

/**
 * A stored layout. Every layout the `with…` edits return passes it. An entry
 * with a field this client does not know fails, so no reader drops it silently.
 */
export const columnLayoutSchema = z
  .array(
    z
      .object({
        id: z.string().min(1).max(128),
        width: z.number().int().min(MIN_WIDTH).max(MAX_WIDTH).optional(),
      })
      .strict()
  )
  .max(MAX_COLUMNS)
  .refine(
    (layout) => new Set(layout.map((entry) => entry.id)).size === layout.length
  );

/** The narrowest and the widest width a column can be given, in CSS pixels. */
export function columnWidthLimits(spec: ColumnSpec) {
  const minWidth = Math.max(spec.minWidth, MIN_WIDTH);
  const maxWidth = Math.max(
    Math.min(spec.maxWidth ?? MAX_WIDTH, MAX_WIDTH),
    minWidth
  );
  return { minWidth, maxWidth };
}

function clampWidth(spec: ColumnSpec, width: number): number {
  const { minWidth, maxWidth } = columnWidthLimits(spec);
  return Math.min(Math.max(Math.round(width), minWidth), maxWidth);
}

/**
 * The columns to draw, left to right: the layout's, or `defaultIds` while
 * there is no layout. An id that `available` lacks is skipped.
 */
export function resolveColumnLayout<Spec extends ColumnSpec>(
  layout: ColumnLayout | undefined,
  available: readonly Spec[],
  defaultIds: readonly string[]
): ResolvedColumn<Spec>[] {
  const entries: readonly ColumnLayoutEntry[] =
    layout ?? defaultIds.map((id) => ({ id }));

  return entries.flatMap((entry) => {
    const spec = available.find((column) => column.id === entry.id);
    if (!spec) return [];

    const sized = entry.width !== undefined;
    const width = clampWidth(spec, entry.width ?? spec.defaultWidth);
    return [{ spec, width, sized }];
  });
}

/**
 * The layout every edit starts from: `layout` itself, or the default columns
 * written out while there is none.
 *
 * A set layout keeps the entries `available` lacks. They stay hidden, and an
 * edit made while a host's columns are still loading does not drop them.
 */
export function explicitColumnLayout(
  layout: ColumnLayout | undefined,
  available: readonly ColumnSpec[],
  defaultIds: readonly string[]
): ColumnLayout {
  if (layout) return layout;

  return resolveColumnLayout(undefined, available, defaultIds).map(
    (column) => ({ id: column.spec.id })
  );
}

/** The layout with column `id` shown, last. Unchanged when it can't be shown. */
export function withColumnShown(
  layout: ColumnLayout | undefined,
  available: readonly ColumnSpec[],
  defaultIds: readonly string[],
  id: string
): ColumnLayout {
  const current = explicitColumnLayout(layout, available, defaultIds);
  const offered = (columnId: string) =>
    available.some((column) => column.id === columnId);

  if (!offered(id) || current.some((entry) => entry.id === id)) return current;

  const shown = [...current, { id }];
  if (shown.length <= MAX_COLUMNS) return shown;

  // A full layout makes room by dropping the columns no longer offered.
  const pruned = shown.filter((entry) => offered(entry.id));
  return pruned.length <= MAX_COLUMNS ? pruned : current;
}

/** The layout without column `id`. Showing it again gives its default width. */
export function withColumnHidden(
  layout: ColumnLayout | undefined,
  available: readonly ColumnSpec[],
  defaultIds: readonly string[],
  id: string
): ColumnLayout {
  const current = explicitColumnLayout(layout, available, defaultIds);
  if (!current.some((entry) => entry.id === id)) return current;

  return current.filter((entry) => entry.id !== id);
}

/**
 * The layout with shown column `id` at `width`, clamped to the column's
 * `minWidth` and its `maxWidth` (960 at most). Unchanged for a hidden or
 * unknown column.
 */
export function withColumnWidth(
  layout: ColumnLayout | undefined,
  available: readonly ColumnSpec[],
  defaultIds: readonly string[],
  id: string,
  width: number
): ColumnLayout {
  const current = explicitColumnLayout(layout, available, defaultIds);
  const spec = available.find((column) => column.id === id);
  if (!spec || !current.some((entry) => entry.id === id)) return current;

  const clamped = clampWidth(spec, width);
  return current.map((entry) =>
    entry.id === id ? { id, width: clamped } : entry
  );
}

/** The layout with each shown column that `widths` names at its width there. */
export function withColumnWidths(
  layout: ColumnLayout | undefined,
  available: readonly ColumnSpec[],
  defaultIds: readonly string[],
  widths: ColumnWidths
): ColumnLayout {
  return Object.entries(widths).reduce(
    (sized, [id, width]) =>
      withColumnWidth(sized, available, defaultIds, id, width),
    explicitColumnLayout(layout, available, defaultIds)
  );
}

/**
 * The layout with column `id` moved to just before or after `targetId`.
 * Unchanged when either is hidden or they are the same.
 */
export function withColumnMoved(
  layout: ColumnLayout | undefined,
  available: readonly ColumnSpec[],
  defaultIds: readonly string[],
  id: string,
  targetId: string,
  edge: 'before' | 'after'
): ColumnLayout {
  const current = explicitColumnLayout(layout, available, defaultIds);
  const order = moveBeside(
    current.map((entry) => entry.id),
    id,
    targetId,
    edge
  );
  if (!order) return current;

  return order.flatMap(
    (columnId) => current.find((entry) => entry.id === columnId) ?? []
  );
}

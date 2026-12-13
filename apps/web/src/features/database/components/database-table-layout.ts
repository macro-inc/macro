/** A row's height until one is measured. */
export const DATABASE_ROW_HEIGHT = 47;

/**
 * The row-number gutter, data columns, and optional add-column slot. A compact
 * table's gutter is a rem narrower, and once it has columns its add-column
 * slot fits only a plus.
 */
export function databaseTableTracks(
  widths: readonly (number | undefined)[],
  hasAddColumn = false,
  compact = false
) {
  const columns = widths.map((width, index) => {
    if (width !== undefined) return `${width}px`;
    return index === 0
      ? `min(var(--database-title-column-width, 18rem), max(9rem, calc(100cqw - ${compact ? '10.5rem' : '11.5rem'})))`
      : '12rem';
  });
  return [
    compact ? '1.75rem' : '2.75rem',
    ...columns,
    ...(hasAddColumn ? [compact && widths.length ? '2.5rem' : '8.75rem'] : []),
  ].join(' ');
}

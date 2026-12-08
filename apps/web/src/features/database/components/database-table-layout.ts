/** A row's height until one is measured. */
export const DATABASE_ROW_HEIGHT = 47;

/** The row-number gutter, data columns, and optional add-column slot. */
export function databaseTableTracks(
  widths: readonly (number | undefined)[],
  hasAddColumn = false
) {
  const columns = widths.map((width, index) => {
    if (width !== undefined) return `${width}px`;
    return index === 0
      ? 'min(var(--database-title-column-width, 18rem), max(9rem, calc(100cqw - 11.5rem)))'
      : '12rem';
  });
  return ['2.75rem', ...columns, ...(hasAddColumn ? ['8.75rem'] : [])].join(
    ' '
  );
}

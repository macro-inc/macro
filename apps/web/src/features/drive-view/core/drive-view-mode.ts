import { match } from 'ts-pattern';

export type DriveViewMode = 'list' | 'grid';

export type DriveRootBrowseMode = 'browse' | 'all';

export type DriveSortDirection = 'asc' | 'desc';

export type GridMoveDirection =
  | 'left'
  | 'right'
  | 'up'
  | 'down'
  | 'home'
  | 'end';

/** Anything but Grid, including a stored `columns` from before, reads as List. */
export function parseDriveViewMode(value: unknown): DriveViewMode {
  return value === 'grid' ? 'grid' : 'list';
}

export function parseDriveRootBrowseMode(value: unknown): DriveRootBrowseMode {
  if (value === 'all') return 'all';
  return 'browse';
}

/**
 * Computes the next focused index for 2D keyboard navigation in a responsive
 * grid layout. Clamps cleanly at the grid edges without wrapping unexpectedly.
 */
export function gridNextIndex(
  currentIndex: number,
  total: number,
  columns: number,
  direction: GridMoveDirection
): number {
  if (total <= 0) return -1;
  const cols = Math.max(1, Math.floor(columns));
  const clamped = currentIndex < 0 ? 0 : Math.min(currentIndex, total - 1);

  return match(direction)
    .with('home', () => 0)
    .with('end', () => total - 1)
    .with('left', () => (currentIndex < 0 ? 0 : Math.max(0, clamped - 1)))
    .with('right', () =>
      currentIndex < 0 ? 0 : Math.min(total - 1, clamped + 1)
    )
    .with('up', () => {
      if (currentIndex < 0) return 0;
      return clamped - cols >= 0 ? clamped - cols : clamped;
    })
    .with('down', () => {
      if (currentIndex < 0) return 0;
      const target = clamped + cols;
      if (target < total) return target;
      const currentRow = Math.floor(clamped / cols);
      const lastRow = Math.floor((total - 1) / cols);
      return currentRow < lastRow ? total - 1 : clamped;
    })
    .exhaustive();
}

/** One grid of cards as laid out: how many cards and how many columns. */
export type GridBand = { count: number; columns: number };

/**
 * The next focused index over cards in grids stacked top to bottom (Folders
 * above Files), each with its own column count. Up and Down keep the column
 * and cross into the grid above or below; the other moves step the flat order.
 */
export function gridBandsNextIndex(
  currentIndex: number,
  bands: readonly GridBand[],
  direction: GridMoveDirection
): number {
  const filled = bands.filter((band) => band.count > 0);
  const total = filled.reduce((sum, band) => sum + band.count, 0);
  if (total === 0) return -1;
  if (currentIndex < 0 || (direction !== 'up' && direction !== 'down')) {
    return gridNextIndex(currentIndex, total, 1, direction);
  }

  const clamped = Math.min(currentIndex, total - 1);
  let bandIndex = 0;
  let start = 0;
  while (clamped >= start + filled[bandIndex].count) {
    start += filled[bandIndex].count;
    bandIndex += 1;
  }
  const band = filled[bandIndex];
  const local = clamped - start;
  const moved = gridNextIndex(local, band.count, band.columns, direction);
  if (moved !== local) return start + moved;

  const column = local % Math.max(1, Math.floor(band.columns));
  if (direction === 'down') {
    const next = filled[bandIndex + 1];
    if (!next) return clamped;
    const nextColumns = Math.max(1, Math.floor(next.columns));
    return (
      start + band.count + Math.min(column, nextColumns - 1, next.count - 1)
    );
  }
  const previous = filled[bandIndex - 1];
  if (!previous) return clamped;
  const previousColumns = Math.max(1, Math.floor(previous.columns));
  const lastRowStart =
    Math.floor((previous.count - 1) / previousColumns) * previousColumns;
  return (
    start - previous.count + Math.min(lastRowStart + column, previous.count - 1)
  );
}

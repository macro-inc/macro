import { describe, expect, it } from 'vitest';
import {
  gridBandsNextIndex,
  gridNextIndex,
  parseDriveRootBrowseMode,
  parseDriveViewMode,
} from './drive-view-mode';

describe('drive-view-mode', () => {
  it('parses view and root browse modes with safe fallbacks', () => {
    expect(parseDriveViewMode('list')).toBe('list');
    expect(parseDriveViewMode('grid')).toBe('grid');
    expect(parseDriveViewMode('columns')).toBe('list');
    expect(parseDriveViewMode('unknown')).toBe('list');
    expect(parseDriveViewMode(null)).toBe('list');

    expect(parseDriveRootBrowseMode('browse')).toBe('browse');
    expect(parseDriveRootBrowseMode('all')).toBe('all');
    expect(parseDriveRootBrowseMode('other')).toBe('browse');
  });

  it('navigates 2D grid indices cleanly across full and ragged last rows', () => {
    // 10 items in 4 columns:
    // [0, 1, 2, 3]
    // [4, 5, 6, 7]
    // [8, 9]
    expect(gridNextIndex(0, 0, 4, 'right')).toBe(-1);
    expect(gridNextIndex(-1, 10, 4, 'right')).toBe(0);
    expect(gridNextIndex(-1, 10, 4, 'end')).toBe(9);
    expect(gridNextIndex(5, 10, 4, 'home')).toBe(0);
    expect(gridNextIndex(0, 10, 4, 'left')).toBe(0);
    expect(gridNextIndex(9, 10, 4, 'right')).toBe(9);
    expect(gridNextIndex(2, 10, 4, 'down')).toBe(6);
    // Row 1 col 3 -> ragged row 2 clamps to last item (9)
    expect(gridNextIndex(7, 10, 4, 'down')).toBe(9);
    // Already on last row -> stays put
    expect(gridNextIndex(8, 10, 4, 'down')).toBe(8);
    expect(gridNextIndex(9, 10, 4, 'up')).toBe(5);
    expect(gridNextIndex(1, 10, 4, 'up')).toBe(1);
  });

  it('keeps the column across stacked grids with their own column counts', () => {
    // Folders, 5 in 3 columns:   Files, 6 in 4 columns:
    // [0, 1, 2]                  [5, 6, 7, 8]
    // [3, 4]                     [9, 10]
    const bands = [
      { count: 5, columns: 3 },
      { count: 6, columns: 4 },
    ];
    expect(gridBandsNextIndex(0, bands, 'down')).toBe(3);
    // A column the ragged last row lacks clamps to its last card.
    expect(gridBandsNextIndex(2, bands, 'down')).toBe(4);
    // The last folder row continues into the first file row, same column.
    expect(gridBandsNextIndex(3, bands, 'down')).toBe(5);
    expect(gridBandsNextIndex(4, bands, 'down')).toBe(6);
    expect(gridBandsNextIndex(6, bands, 'down')).toBe(10);
    expect(gridBandsNextIndex(9, bands, 'down')).toBe(9);
    // The first file row climbs into the last folder row, clamped to its end.
    expect(gridBandsNextIndex(5, bands, 'up')).toBe(3);
    expect(gridBandsNextIndex(8, bands, 'up')).toBe(4);
    expect(gridBandsNextIndex(10, bands, 'up')).toBe(6);
    expect(gridBandsNextIndex(1, bands, 'up')).toBe(1);
    // Left, Right, Home and End walk the flat order across bands.
    expect(gridBandsNextIndex(4, bands, 'right')).toBe(5);
    expect(gridBandsNextIndex(5, bands, 'left')).toBe(4);
    expect(gridBandsNextIndex(7, bands, 'home')).toBe(0);
    expect(gridBandsNextIndex(0, bands, 'end')).toBe(10);
    // A column the next grid lacks lands at the end of its first row.
    expect(
      gridBandsNextIndex(
        3,
        [
          { count: 4, columns: 4 },
          { count: 6, columns: 3 },
        ],
        'down'
      )
    ).toBe(6);
    // Empty bands are skipped; no cards means no target.
    expect(
      gridBandsNextIndex(0, [{ count: 0, columns: 3 }, ...bands], 'down')
    ).toBe(3);
    expect(gridBandsNextIndex(-1, bands, 'down')).toBe(0);
    expect(gridBandsNextIndex(0, [], 'down')).toBe(-1);
  });
});

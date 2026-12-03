import { describe, expect, it } from 'vitest';
import {
  backdropRows,
  GRID_GAP_PX,
  GRID_ROW_PX,
  gridBreakout,
  gridLanding,
  placeWidget,
  resizeByKey,
  resizeTo,
  sizedHeight,
  slotUnits,
  startingSize,
  widgetColumns,
} from './widget-grid';

// A 4-column grid 712px wide: columns of 166px, 182px apart.
const GRID = { gridLeft: 0, gridWidth: 712 };
const PITCH = 182;

describe('slotUnits', () => {
  it('spans whole rows for a sized widget and the content for a fitted one', () => {
    expect(slotUnits({ columns: 2, rows: 3 }, 0) * 8).toBe(3 * GRID_ROW_PX);
    expect(slotUnits(undefined, 100)).toBe(Math.ceil((100 + GRID_GAP_PX) / 8));
    expect(slotUnits(undefined, 0)).toBe(2);
  });
});

describe('startingSize', () => {
  it('keeps a size, or spans half the grid at the height it shows', () => {
    expect(startingSize({ columns: 1, rows: 4 }, 900)).toEqual({
      columns: 1,
      rows: 4,
    });
    expect(startingSize(undefined, sizedHeight(5))).toEqual({
      columns: 2,
      rows: 5,
    });
    expect(startingSize(undefined, 10)).toEqual({ columns: 2, rows: 2 });
    expect(startingSize(undefined, 5000)).toEqual({ columns: 2, rows: 12 });
  });
});

describe('widgetColumns', () => {
  it('lays an unsized widget out two to a row', () => {
    expect(widgetColumns(undefined)).toBe(2);
    expect(widgetColumns({ columns: 3, rows: 4 })).toBe(3);
  });
});

describe('resizeTo', () => {
  it('snaps the corner to the nearest cell', () => {
    expect(
      resizeTo({
        ...GRID,
        origin: { left: 0, top: 0 },
        pointer: { x: 2 * PITCH - GRID_GAP_PX + 20, y: sizedHeight(3) - 10 },
      })
    ).toEqual({ columns: 2, rows: 3 });
  });

  it('stays within the grid from the column it starts in', () => {
    expect(
      resizeTo({
        ...GRID,
        origin: { left: 2 * PITCH, top: 0 },
        pointer: { x: 5000, y: 5000 },
      })
    ).toEqual({ columns: 2, rows: 12 });
    expect(
      resizeTo({
        ...GRID,
        origin: { left: 0, top: 0 },
        pointer: { x: -50, y: -50 },
      })
    ).toEqual({ columns: 1, rows: 2 });
  });
});

describe('resizeByKey', () => {
  it('steps a cell at a time within bounds', () => {
    const size = { columns: 4, rows: 2 };
    expect(resizeByKey(size, 'ArrowLeft')).toEqual({ columns: 3, rows: 2 });
    expect(resizeByKey(size, 'ArrowRight')).toEqual(size);
    expect(resizeByKey(size, 'ArrowUp')).toEqual(size);
    expect(resizeByKey(size, 'ArrowDown')).toEqual({ columns: 4, rows: 3 });
    expect(resizeByKey(size, 'Enter')).toBeUndefined();
  });
});

describe('gridLanding', () => {
  // a b on the first row, c spanning the second.
  const items = [
    { id: 'a', rect: { left: 0, right: 100, top: 0, bottom: 100 } },
    { id: 'b', rect: { left: 116, right: 216, top: 0, bottom: 100 } },
    { id: 'c', rect: { left: 0, right: 216, top: 116, bottom: 216 } },
  ];

  it('lands beside the widget under the pointer, on its nearer side', () => {
    expect(
      gridLanding({ pointer: { x: 10, y: 150 }, items, draggedId: 'a' })
    ).toMatchObject({ targetId: 'c', edge: 'before', line: { x: -8 } });
    expect(
      gridLanding({ pointer: { x: 200, y: 50 }, items, draggedId: 'a' })
    ).toMatchObject({ targetId: 'b', edge: 'after', line: { x: 224 } });
  });

  it('lands beside the nearest widget in a gap', () => {
    expect(
      gridLanding({ pointer: { x: 10, y: 300 }, items, draggedId: 'a' })
    ).toMatchObject({ targetId: 'c' });
  });

  it('refuses a drop that changes nothing', () => {
    expect(
      gridLanding({ pointer: { x: 10, y: 50 }, items, draggedId: 'a' })
    ).toBeUndefined();
    expect(
      gridLanding({ pointer: { x: 120, y: 50 }, items, draggedId: 'a' })
    ).toBeUndefined();
  });
});

describe('placeWidget', () => {
  it('moves a widget to either side of another', () => {
    expect(placeWidget(['a', 'b', 'c'], 'a', 'c', 'after')).toEqual([
      'b',
      'c',
      'a',
    ]);
    expect(placeWidget(['a', 'b', 'c'], 'c', 'a', 'before')).toEqual([
      'c',
      'a',
      'b',
    ]);
  });

  it('keeps the order for an unknown widget', () => {
    expect(placeWidget(['a', 'b'], 'z', 'a', 'before')).toEqual(['a', 'b']);
    expect(placeWidget(['a', 'b'], 'a', 'z', 'before')).toEqual(['a', 'b']);
  });
});

describe('gridBreakout', () => {
  it('widens to the pane, up to the cap, centred on the column', () => {
    expect(gridBreakout(720, 1000)).toEqual({ width: 1000, offset: -140 });
    expect(gridBreakout(720, 2000)).toEqual({ width: 1200, offset: -240 });
  });

  it('never narrows below the column', () => {
    expect(gridBreakout(600, 500)).toEqual({ width: 600, offset: 0 });
  });
});

describe('backdropRows', () => {
  it('covers the grid and one row more', () => {
    expect(backdropRows(0)).toBe(2);
    expect(backdropRows(GRID_ROW_PX * 3)).toBe(4);
    expect(backdropRows(GRID_ROW_PX * 3 + 1)).toBe(5);
  });
});

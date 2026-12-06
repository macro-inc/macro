import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createCellSelection, extendCellRange } from './cell-selection';

const rows = ['one', 'two', 'three', 'four'];
const columns = ['name', 'status', 'notes'];

describe('extending a cell range from the keyboard', () => {
  it('moves the focus corner one cell and keeps the anchor', () => {
    const range = {
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'status' },
    };

    expect(
      extendCellRange(range, { key: 'ArrowDown', toEdge: false }, rows, columns)
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'three', columnId: 'status' },
    });
    expect(
      extendCellRange(
        range,
        { key: 'ArrowRight', toEdge: false },
        rows,
        columns
      )
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'notes' },
    });
  });

  it('shrinks a range back toward its anchor and reverses past it', () => {
    const range = {
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'three', columnId: 'status' },
    };

    const shrunk = extendCellRange(
      range,
      { key: 'ArrowUp', toEdge: false },
      rows,
      columns
    );
    const reversed = extendCellRange(
      shrunk,
      { key: 'ArrowUp', toEdge: false },
      rows,
      columns
    );

    expect(shrunk).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'status' },
    });
    expect(reversed).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'one', columnId: 'status' },
    });
  });

  it('stops at the edges of the grid', () => {
    const range = {
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'one', columnId: 'name' },
    };

    expect(
      extendCellRange(range, { key: 'ArrowUp', toEdge: false }, rows, columns)
    ).toEqual(range);
    expect(
      extendCellRange(range, { key: 'ArrowLeft', toEdge: false }, rows, columns)
    ).toEqual(range);
    expect(
      extendCellRange(
        {
          anchor: { rowId: 'two', columnId: 'status' },
          focus: { rowId: 'four', columnId: 'notes' },
        },
        { key: 'ArrowDown', toEdge: false },
        rows,
        columns
      )
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'four', columnId: 'notes' },
    });
  });

  it('jumps to the edge of the data with Cmd/Ctrl and to the row ends with Home and End', () => {
    const range = {
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'status' },
    };

    expect(
      extendCellRange(range, { key: 'ArrowDown', toEdge: true }, rows, columns)
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'four', columnId: 'status' },
    });
    expect(
      extendCellRange(range, { key: 'ArrowUp', toEdge: true }, rows, columns)
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'one', columnId: 'status' },
    });
    expect(
      extendCellRange(range, { key: 'ArrowLeft', toEdge: true }, rows, columns)
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'name' },
    });
    expect(
      extendCellRange(range, { key: 'Home', toEdge: false }, rows, columns)
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'name' },
    });
    expect(
      extendCellRange(range, { key: 'End', toEdge: false }, rows, columns)
    ).toEqual({
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'two', columnId: 'notes' },
    });
  });

  it('leaves a range whose focus left the view unchanged', () => {
    const range = {
      anchor: { rowId: 'two', columnId: 'status' },
      focus: { rowId: 'gone', columnId: 'status' },
    };

    expect(
      extendCellRange(range, { key: 'ArrowDown', toEdge: false }, rows, columns)
    ).toBe(range);
  });
});

describe('cell positions', () => {
  it('keeps positions stable for value changes and updates them when rows or columns move', () => {
    createRoot((dispose) => {
      const [rows, setRows] = createSignal([
        { id: 'one', name: 'First' },
        { id: 'two', name: 'Second' },
      ]);
      const [columns, setColumns] = createSignal(['name', 'notes']);
      const selection = createCellSelection({
        rows: () => rows().map((row) => row.id),
        columns,
        canSelectRow: () => true,
        cellAt: () => undefined,
        onChange: () => {},
        focus: () => {},
        focusCell: () => {},
      });
      const rowPositions = selection.rowIndex();
      const columnPositions = selection.columnIndex();
      setRows([
        { id: 'one', name: 'Changed' },
        { id: 'two', name: 'Second' },
      ]);
      setColumns(['name', 'notes']);
      expect(selection.rowIndex()).toBe(rowPositions);
      expect(selection.columnIndex()).toBe(columnPositions);

      setRows([
        { id: 'two', name: 'Second' },
        { id: 'three', name: 'Third' },
        { id: 'one', name: 'Changed' },
      ]);
      setColumns(['notes']);
      expect([...selection.rowIndex()]).toEqual([
        ['two', 0],
        ['three', 1],
        ['one', 2],
      ]);
      expect([...selection.columnIndex()]).toEqual([['notes', 0]]);
      dispose();
    });
  });

  it('lets Shift-click open cells opted into shift-open instead of extending a cell range', () => {
    createRoot((dispose) => {
      const firstCell = document.createElement('div');
      firstCell.dataset.gridCell = '';
      const secondCell = document.createElement('div');
      secondCell.dataset.gridCell = '';
      const shiftOpenButton = document.createElement('button');
      shiftOpenButton.setAttribute('data-cell-shift-open', '');
      secondCell.appendChild(shiftOpenButton);
      const ordinaryButton = document.createElement('button');
      secondCell.appendChild(ordinaryButton);

      const selection = createCellSelection({
        rows: () => ['one', 'two'],
        columns: () => ['name'],
        canSelectRow: () => true,
        cellAt: (target) => {
          if (target instanceof Node && firstCell.contains(target))
            return { rowId: 'one', columnId: 'name' };
          if (target instanceof Node && secondCell.contains(target))
            return { rowId: 'two', columnId: 'name' };
          return undefined;
        },
        onChange: () => {},
        focus: () => {},
        focusCell: () => {},
      });

      const downOnFirst = new MouseEvent('pointerdown', {
        button: 0,
        bubbles: true,
        cancelable: true,
      }) as PointerEvent;
      Object.defineProperty(downOnFirst, 'target', { value: firstCell });
      selection.pointerDown(downOnFirst);

      // Shift-clicking an opted-in mention opener must not select a range or suppress click.
      const shiftDownOpen = new MouseEvent('pointerdown', {
        button: 0,
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }) as PointerEvent;
      Object.defineProperty(shiftDownOpen, 'target', {
        value: shiftOpenButton,
      });
      selection.pointerDown(shiftDownOpen);
      expect(shiftDownOpen.defaultPrevented).toBe(false);
      expect(selection.range()).toBeUndefined();
      const clickOpen = new MouseEvent('click', {
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      });
      selection.click(clickOpen);
      expect(clickOpen.defaultPrevented).toBe(false);

      // Ordinary cells keep Shift-click range selection unchanged.
      const shiftDownOrdinary = new MouseEvent('pointerdown', {
        button: 0,
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }) as PointerEvent;
      Object.defineProperty(shiftDownOrdinary, 'target', {
        value: ordinaryButton,
      });
      selection.pointerDown(shiftDownOrdinary);
      expect(shiftDownOrdinary.defaultPrevented).toBe(true);
      expect(selection.range()).toEqual({
        anchor: { rowId: 'one', columnId: 'name' },
        focus: { rowId: 'two', columnId: 'name' },
      });
      const clickOrdinary = new MouseEvent('click', {
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      });
      selection.click(clickOrdinary);
      expect(clickOrdinary.defaultPrevented).toBe(true);

      dispose();
    });
  });
});

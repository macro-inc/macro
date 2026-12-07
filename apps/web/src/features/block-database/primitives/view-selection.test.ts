import { batch, createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
import {
  createDatabaseViewSelection,
  followRouteLocation,
} from './view-selection';

it('restores and saves the selected view when identity arrives after mounting', () => {
  createRoot((dispose) => {
    const [userId, setUserId] = createSignal<string>();
    const values = new Map([
      ['wolf', '{"tableId":"deals","views":{"deals":"board"}}'],
      ['alex', '{"tableId":"contacts","views":{}}'],
    ]);
    const [selection, select] = createDatabaseViewSelection(userId, {
      read: (id) => values.get(id) ?? null,
      write: (id, value) => values.set(id, value),
    });
    expect(selection()).toEqual({ views: {} });
    setUserId('wolf');
    expect(selection()).toEqual({
      tableId: 'deals',
      views: { deals: 'board' },
    });
    select((current) => ({ ...current, tableId: 'contacts' }));
    expect(values.get('wolf')).toBe(
      '{"tableId":"contacts","views":{"deals":"board"}}'
    );
    setUserId('alex');
    expect(selection()).toEqual({ tableId: 'contacts', views: {} });
    expect(values.get('wolf')).toBe(
      '{"tableId":"contacts","views":{"deals":"board"}}'
    );
    dispose();
  });
});

it('opens the table and view the route names once the viewer is known, then clears the route', () => {
  const [tableId, setTableId] = createSignal('');
  const [viewId, setViewId] = createSignal('');
  const [userId, setUserId] = createSignal<string>();
  const consumed = vi.fn(() => {
    batch(() => {
      setTableId('');
      setViewId('');
    });
  });
  const values = new Map([
    ['wolf', '{"tableId":"table-1","views":{"table-1":"grid"}}'],
  ]);
  const { selection, dispose } = createRoot((dispose) => {
    const [selection, select] = createDatabaseViewSelection(userId, {
      read: (id) => values.get(id) ?? null,
      write: (id, value) => values.set(id, value),
    });
    followRouteLocation({ tableId, viewId }, userId, select, consumed);
    return { selection, dispose };
  });
  batch(() => {
    setTableId('activities');
    setViewId('timeline');
  });
  expect(consumed).not.toHaveBeenCalled();
  setUserId('wolf');
  expect(selection()).toEqual({
    tableId: 'activities',
    views: { 'table-1': 'grid', activities: 'timeline' },
  });
  expect(consumed).toHaveBeenCalledTimes(1);
  expect(values.get('wolf')).toBe(
    '{"tableId":"activities","views":{"table-1":"grid","activities":"timeline"}}'
  );
  dispose();
});

it('shows the row the route names in its table, then clears the route', () => {
  const [tableId, setTableId] = createSignal('');
  const [rowId, setRowId] = createSignal('');
  const consumed = vi.fn(() => {
    batch(() => {
      setTableId('');
      setRowId('');
    });
  });
  const openRow = vi.fn();
  const { selection, dispose } = createRoot((dispose) => {
    const [selection, select] = createDatabaseViewSelection(() => 'wolf', {
      read: () => null,
      write: () => {},
    });
    followRouteLocation(
      { tableId, viewId: () => '', rowId },
      () => 'wolf',
      select,
      consumed,
      openRow
    );
    return { selection, dispose };
  });
  batch(() => {
    setTableId('shots');
    setRowId('row-c');
  });
  expect(selection().tableId).toBe('shots');
  expect(openRow).toHaveBeenCalledExactlyOnceWith('shots', 'row-c');
  expect(consumed).toHaveBeenCalledOnce();

  // A table link alone opens the table and no row.
  setTableId('crew');
  expect(selection().tableId).toBe('crew');
  expect(openRow).toHaveBeenCalledOnce();
  dispose();
});

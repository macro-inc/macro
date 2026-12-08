import { createComputed, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createSearchRowItem, createSearchRows } from './create-search-rows';

type Row = { id: string; searchKey?: string; name: string };

const row = (id: string, name: string, searchKey?: string): Row =>
  searchKey ? { id, name, searchKey } : { id, name };
const rowKey = (item: Row) => item.searchKey ?? item.id;

describe('createSearchRows', () => {
  it('lists the same keys when a keystroke answers new objects', () => {
    createRoot((dispose) => {
      const [items, setItems] = createSignal([row('a', 'A'), row('b', 'B')]);
      const rows = createSearchRows(items, rowKey);
      const keys = rows.keys();

      setItems([row('a', 'A'), row('b', 'B renamed')]);
      expect(rows.keys()).toBe(keys);
      expect(rows.item('b')?.name).toBe('B renamed');

      setItems([row('c', 'C'), row('a', 'A')]);
      expect(rows.keys()).toEqual(['c', 'a']);
      expect(rows.item('b')).toBeUndefined();
      dispose();
    });
  });

  it('lists each occurrence of a repeated key under its own key', () => {
    createRoot((dispose) => {
      const [items] = createSignal([
        row('a', 'First', 'same'),
        row('b', 'Second', 'same'),
      ]);
      const rows = createSearchRows(items, rowKey);
      const keys = rows.keys();
      expect(new Set(keys).size).toBe(2);
      expect(keys.map((key) => rows.item(key)?.name)).toEqual([
        'First',
        'Second',
      ]);
      dispose();
    });
  });
});

describe('createSearchRowItem', () => {
  it('keeps its object and updates only the fields that changed', () => {
    createRoot((dispose) => {
      const [source, setSource] = createSignal(row('a', 'A'));
      const item = createSearchRowItem(source);
      const first = item();
      const names: string[] = [];
      const ids: string[] = [];
      createComputed(() => names.push(first.name));
      createComputed(() => ids.push(first.id));

      setSource(row('a', 'A'));
      setSource(row('a', 'A renamed'));
      expect(item()).toBe(first);
      expect(names).toEqual(['A', 'A renamed']);
      expect(ids).toEqual(['a']);
      dispose();
    });
  });
});

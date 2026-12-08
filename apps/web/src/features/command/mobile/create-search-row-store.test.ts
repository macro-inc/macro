import { createComputed, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createSearchRowStore } from './create-search-row-store';

type Row = { id: string; searchKey?: string; name: string };

const row = (id: string, name: string, searchKey?: string): Row =>
  searchKey ? { id, name, searchKey } : { id, name };
const rowKey = (item: Row) => item.searchKey ?? item.id;

describe('createSearchRowStore', () => {
  it('keeps the row object of a result that survives a new ranking', () => {
    createRoot((dispose) => {
      const [items, setItems] = createSignal([row('a', 'A'), row('b', 'B')]);
      const rows = createSearchRowStore(items, rowKey);
      const [a, b] = rows();

      // A keystroke ranks new objects, in a new order, with a new result.
      setItems([row('c', 'C'), row('b', 'B'), row('a', 'A')]);
      expect(rows().map((item) => item.id)).toEqual(['c', 'b', 'a']);
      expect(rows()[1]).toBe(b);
      expect(rows()[2]).toBe(a);
      dispose();
    });
  });

  it('updates a changed field in place for the row that reads it', () => {
    createRoot((dispose) => {
      const [items, setItems] = createSignal([row('a', 'A')]);
      const rows = createSearchRowStore(items, rowKey);
      const first = rows()[0];
      const names: string[] = [];
      createComputed(() => names.push(first?.name ?? ''));

      setItems([row('a', 'A renamed')]);
      expect(rows()[0]).toBe(first);
      expect(names).toEqual(['A', 'A renamed']);
      dispose();
    });
  });

  it('lists each occurrence of a repeated key as its own row', () => {
    createRoot((dispose) => {
      const [items, setItems] = createSignal([
        row('a', 'First', 'same'),
        row('b', 'Second', 'same'),
      ]);
      const rows = createSearchRowStore(items, rowKey);
      expect(rows().map((item) => item.name)).toEqual(['First', 'Second']);
      const [first, second] = rows();

      setItems([row('a', 'First', 'same'), row('b', 'Second', 'same')]);
      expect(rows()[0]).toBe(first);
      expect(rows()[1]).toBe(second);
      dispose();
    });
  });
});

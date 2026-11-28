import { createMemo, createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createStampFloors } from './stamp-floors';

describe('stamp floors', () => {
  it('maps a reader again when a floor rises above what it read', () => {
    const floors = createStampFloors();
    createRoot((dispose) => {
      let runs = 0;
      const resolved = createMemo(() => {
        runs += 1;
        return floors.resolve('e-1', '2026-09-01T00:00:00Z');
      });
      expect(resolved()).toBe('2026-09-01T00:00:00Z');

      floors.raise('e-1', '2026-09-02T00:00:00Z');
      expect(resolved()).toBe('2026-09-02T00:00:00Z');
      expect(runs).toBe(2);

      // An older stamp changes nothing, so nothing maps again.
      floors.raise('e-1', '2026-08-01T00:00:00Z');
      expect(resolved()).toBe('2026-09-02T00:00:00Z');
      expect(runs).toBe(2);
      dispose();
    });
  });

  it('maps no reader of another entity again when a floor rises', () => {
    const floors = createStampFloors({ retainForMs: 60_000 });
    createRoot((dispose) => {
      let runs = 0;
      const other = createMemo(() => {
        runs += 1;
        return floors.resolve('e-2', '2026-09-01T00:00:00Z');
      });
      expect(other()).toBe('2026-09-01T00:00:00Z');

      floors.raise('e-1', '2026-09-02T00:00:00Z');
      expect(other()).toBe('2026-09-01T00:00:00Z');
      expect(floors.has('e-1')).toBe(true);
      expect(runs).toBe(1);

      floors.raise('e-2', '2026-09-03T00:00:00Z');
      expect(other()).toBe('2026-09-03T00:00:00Z');
      expect(runs).toBe(2);
      dispose();
    });
  });

  it('raises inside a computation without depending on its own write', () => {
    const floors = createStampFloors();
    createRoot((dispose) => {
      let runs = 0;
      const raised = createMemo(() => {
        runs += 1;
        floors.raise('e-1', '2026-09-02T00:00:00Z');
        return runs;
      });
      expect(raised()).toBe(1);
      floors.raise('e-2', '2026-09-03T00:00:00Z');
      expect(raised()).toBe(1);
      dispose();
    });
  });
});

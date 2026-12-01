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

  it.each([
    ['the server caught up with', {}, '2026-09-03T00:00:00Z'],
    ['expired', { retainForMs: 1 }, '2026-09-01T00:00:00Z'],
  ])(
    'clears a floor %s after the read that found it, not inside it',
    async (_label, options, serverValue) => {
      const floors = createStampFloors(options);
      floors.raise('e-1', '2026-09-02T00:00:00Z');
      await new Promise((resolve) => setTimeout(resolve, 5));
      await createRoot(async (dispose) => {
        let runs = 0;
        const resolved = createMemo(() => {
          runs += 1;
          return floors.resolve('e-1', serverValue);
        });
        expect(resolved()).toBe(serverValue);
        expect(runs).toBe(1);

        await Promise.resolve();
        expect(floors.has('e-1')).toBe(false);
        expect(resolved()).toBe(serverValue);
        dispose();
      });
    }
  );

  it.each([
    ['floors that clear on reads', {}],
    ['retained floors', { retainForMs: 60_000 }],
  ])('keeps at most 200 %s, dropping the oldest raise', (_label, options) => {
    // An own touch on an entity no list reads never clears by a read.
    const floors = createStampFloors(options);
    for (let index = 0; index <= 200; index += 1)
      floors.raise(`e-${index}`, '2026-09-02T00:00:00Z');
    expect(floors.has('e-0')).toBe(false);
    expect(floors.has('e-1')).toBe(true);
    expect(floors.has('e-200')).toBe(true);

    // A newer raise of an old floor makes it the newest.
    floors.raise('e-1', '2026-09-03T00:00:00Z');
    floors.raise('e-201', '2026-09-02T00:00:00Z');
    expect(floors.has('e-1')).toBe(true);
    expect(floors.has('e-2')).toBe(false);
  });
});

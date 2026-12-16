import { beforeAll, describe, expect, it } from 'vitest';
import { loadNaturalTimeForTest } from './tests/load-wasm';
import type { NaturalTimeWasmModule } from './wasm-module';

let wasm: NaturalTimeWasmModule;

beforeAll(async () => {
  wasm = await loadNaturalTimeForTest();
});

/** Friday, November 6, 2026, 10am, as the browser passes it. */
const NOW = '2026-11-06T10:00:00';

describe('read across the wasm boundary', () => {
  it('returns a repeat in the shape NaturalTimeRepeat names', () => {
    expect(
      wasm.read('every tue and thu at 2pm until dec 1', NOW, 'start')
    ).toEqual({
      outcome: 'read',
      start: { kind: 'at', local: '2026-11-10T14:00:00' },
      end: undefined,
      repeat: {
        frequency: 'weekly',
        interval: 1,
        weekdays: ['tue', 'thu'],
        nthWeekday: undefined,
        ends: { kind: 'on', date: '2026-12-01' },
      },
      assumed: { meridiem: false, year: false, time: false },
    });
    const monthly = wasm.read('every last friday 5 times', NOW, 'start');
    expect(monthly.outcome === 'read' && monthly.repeat).toEqual({
      frequency: 'monthly',
      interval: 1,
      weekdays: [],
      nthWeekday: { nth: -1, weekday: 'fri' },
      ends: { kind: 'after', count: 5 },
    });
  });

  it('leaves repeat unset on a one-off date', () => {
    const once = wasm.read('tomorrow', NOW, 'start');
    expect(once.outcome === 'read' && once.repeat).toBeUndefined();
  });

  it('names a repeat a calendar cannot hold', () => {
    expect(wasm.read('every hour', NOW, 'start')).toEqual({
      outcome: 'unread',
      error: 'unsupportedRepeat',
    });
  });
});

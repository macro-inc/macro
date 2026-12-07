import { describe, expect, test } from 'bun:test';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import { bootLine } from '../../../events/handlers/lifecycle.ts';

const base: Started = {
  bootId: 'b2',
  reason: 'restart',
  startedAt: '2026-12-01T12:00:00Z',
  versions: { runtime: '0.2.0' },
};
const previous = {
  bootId: 'b1',
  startedAt: '2026-12-01T10:00:00Z',
  stoppedAt: '2026-12-01T11:59:30Z',
  clean: true,
  versions: { runtime: '0.1.0' },
};

describe('bootLine', () => {
  test('says what each boot was, for a person reading the log', () => {
    expect(bootLine({ ...base, reason: 'first_boot' })).toBe(
      'First boot on 0.2.0'
    );
    expect(
      bootLine({ ...base, reason: 'update', previous, downMs: 30_000 })
    ).toBe('Updated to 0.2.0 from 0.1.0, down 30 s');
    expect(bootLine({ ...base, previous, downMs: 4_000 })).toBe(
      'Restarted, down 4 s'
    );
    expect(
      bootLine({
        ...base,
        reason: 'crash',
        previous: { ...previous, clean: false },
        downMs: 120_000,
      })
    ).toBe('Up again after stopping without a clean shutdown, down 120 s');
  });
});

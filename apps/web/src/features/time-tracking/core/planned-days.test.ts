import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  groupPlannedByDay,
  listedFrom,
  nextPlanned,
  taskPlansFrom,
} from './planned-days';

function session(
  id: string,
  startsAt: string,
  endsAt: string,
  minutes: number
) {
  return { id, startsAt, endsAt, minutes };
}

describe('planned sessions in New York', () => {
  beforeEach(() => {
    vi.stubEnv('TZ', 'America/New_York');
  });

  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it('groups sessions by the local day they start on, earliest first', () => {
    const late = session(
      'b',
      '2026-12-12T03:30:00.000Z',
      '2026-12-12T04:30:00.000Z',
      60
    );
    const morning = session(
      'a',
      '2026-12-11T15:00:00.000Z',
      '2026-12-11T16:30:00.000Z',
      90
    );
    const monday = session(
      'c',
      '2026-12-14T14:00:00.000Z',
      '2026-12-14T14:30:00.000Z',
      30
    );
    expect(groupPlannedByDay([monday, late, morning])).toEqual([
      { day: '2026-12-11', minutes: 150, sessions: [morning, late] },
      { day: '2026-12-14', minutes: 30, sessions: [monday] },
    ]);
  });

  it("lists a task's plans from the start of the local day", () => {
    const from = taskPlansFrom(new Date('2026-12-11T03:30:00.000Z'));
    expect(from.toISOString()).toBe('2026-12-10T05:00:00.000Z');
    expect(listedFrom({ endsAt: '2026-12-10T05:00:00.000Z' }, from)).toBe(
      false
    );
    expect(listedFrom({ endsAt: '2026-12-10T05:01:00.000Z' }, from)).toBe(
      true
    );
  });

  it('picks the session under way or still to come that starts first', () => {
    const now = new Date('2026-12-11T15:30:00.000Z');
    const missed = session(
      'a',
      '2026-12-10T15:00:00.000Z',
      '2026-12-10T16:00:00.000Z',
      60
    );
    const underWay = session(
      'b',
      '2026-12-11T15:00:00.000Z',
      '2026-12-11T16:00:00.000Z',
      60
    );
    const later = session(
      'c',
      '2026-12-12T15:00:00.000Z',
      '2026-12-12T16:00:00.000Z',
      60
    );
    expect(nextPlanned([later, missed, underWay], now)).toBe(underWay);
    expect(nextPlanned([missed], now)).toBeUndefined();
  });
});

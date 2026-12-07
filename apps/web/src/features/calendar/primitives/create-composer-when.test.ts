import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { createComposerWhen } from './create-composer-when';

/** A composer's When model over a timed range written in `timeZone`. */
function whenIn(timeZone: string, start: string, end: string) {
  const [range, setRange] = createStore({
    subject: 'event',
    start,
    end,
    allDay: false,
    onStartChange: (value: string): void => setRange('start', value),
    onEndChange: (value: string): void => setRange('end', value),
  });
  const when = createRoot(() =>
    createComposerWhen({
      range,
      setRange: (nextStart, nextEnd) =>
        setRange({ start: nextStart, end: nextEnd }),
      setAllDay: (allDay) => setRange('allDay', allDay),
      timeZone: () => timeZone,
    })
  );
  return { range, when };
}

// Class web-cal-range-zone: when these fail, the wheels of a composer whose
// zone isn't the device's measure its range on the device's clock.
describe("a composer's wheels in a zone other than the device's", () => {
  const systemTimeZone = process.env.TZ;
  beforeEach(() => {
    process.env.TZ = 'Europe/London';
  });
  afterEach(() => {
    process.env.TZ = systemTimeZone;
  });

  it("keep the event's length in its zone when the start moves", () => {
    // 00:30–03:00 is 2.5 hours in New York, 90 minutes on London's clock.
    const { range, when } = whenIn(
      'America/New_York',
      '2030-03-31T00:30',
      '2030-03-31T03:00'
    );
    when.chooseWheelTime('start', '04:00');
    expect({ start: range.start, end: range.end }).toEqual({
      start: '2030-03-31T04:00',
      end: '2030-03-31T06:30',
    });
  });

  it("allow the shortest event as the event's zone counts it", () => {
    // Five minutes after 00:55 is 01:00 in New York; London skips to 02:00.
    const { range, when } = whenIn(
      'America/New_York',
      '2030-03-31T00:55',
      '2030-03-31T01:00'
    );
    when.chooseWheelTime('end', '01:30');
    expect(range.end).toBe('2030-03-31T01:30');
  });

  it('still give the shortest event in the hour the zone repeats', () => {
    const { range, when } = whenIn(
      'America/New_York',
      '2026-11-01T01:55',
      '2026-11-01T02:30'
    );
    when.chooseWheelTime('end', '01:00');
    expect(range.end).toBe('2026-11-01T02:00');
  });
});

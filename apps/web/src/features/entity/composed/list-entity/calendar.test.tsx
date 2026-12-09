import { render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CalendarEventEntity } from '../../types/entity';
import { CalendarEventWhen, formatStampDate } from './calendar';

vi.mock('@core/user', () => ({
  emailToMacroId: (email: string) =>
    email.includes('@') ? `macro|${email}` : undefined,
  getDisplayName: (id: string) =>
    id === 'macro|jacob@macro.com'
      ? 'Jacob Beckerman'
      : id.replace(/^macro\|/, ''),
}));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => null }));
vi.mock('../../entity', () => ({ Entity: {} }));

function event(
  organizer: CalendarEventEntity['organizer']
): CalendarEventEntity {
  return {
    id: 'event',
    name: 'Out of office',
    ownerId: 'macro|gab@macro.com',
    type: 'calendar_event',
    status: 'confirmed',
    isReadOnly: false,
    organizer,
    time: {
      kind: 'timed',
      startsAt: '2026-08-14T04:00:00Z',
      endsAt: '2026-08-15T04:00:00Z',
    },
  };
}

describe('CalendarEventWhen organizer', () => {
  it('names a shared calendar by the name the source supplied, not its address', () => {
    render(() => (
      <CalendarEventWhen
        entity={event({
          name: 'Macro Vacation',
          email: 'c_03728f99@group.calendar.google.com',
        })}
      />
    ));

    expect(screen.getByText('Macro Vacation')).toBeTruthy();
    expect(screen.queryByText(/group\.calendar\.google\.com/)).toBeNull();
  });

  it('prefers the Macro profile name when the organizer has one', () => {
    render(() => (
      <CalendarEventWhen
        entity={event({ name: 'jacob', email: 'jacob@macro.com' })}
      />
    ));

    expect(screen.getByText('Jacob Beckerman')).toBeTruthy();
  });

  it('falls back to the email when the organizer has neither a profile nor a name', () => {
    render(() => (
      <CalendarEventWhen entity={event({ email: 'someone@example.com' })} />
    ));

    expect(screen.getByText('someone@example.com')).toBeTruthy();
  });
});

describe('formatStampDate', () => {
  const systemTimeZone = process.env.TZ;

  beforeEach(() => {
    vi.useFakeTimers({
      now: new Date('2026-12-03T12:00:00Z'),
      toFake: ['Date'],
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    if (systemTimeZone === undefined) delete process.env.TZ;
    else process.env.TZ = systemTimeZone;
  });

  it.each([
    {
      zone: 'America/Los_Angeles',
      case: 'a timed event late in the evening',
      time: {
        kind: 'timed',
        startsAt: '2026-12-25T07:30:00Z',
        endsAt: '2026-12-25T08:00:00Z',
      },
      shown: 'Dec 24',
    },
    {
      zone: 'America/Los_Angeles',
      case: 'a timed event just after midnight',
      time: {
        kind: 'timed',
        startsAt: '2026-12-25T08:30:00Z',
        endsAt: '2026-12-25T09:00:00Z',
      },
      shown: 'Dec 25',
    },
    {
      zone: 'America/Los_Angeles',
      case: 'an all-day event',
      time: { kind: 'allDay', startDate: '2026-12-24', endDate: '2026-12-25' },
      shown: 'Dec 24',
    },
    {
      zone: 'America/Los_Angeles',
      case: 'an all-day event in another year',
      time: { kind: 'allDay', startDate: '2025-07-04', endDate: '2025-07-05' },
      shown: '7/4/25',
    },
    {
      zone: 'Asia/Tokyo',
      case: 'a timed event just after midnight',
      time: {
        kind: 'timed',
        startsAt: '2026-12-24T15:30:00Z',
        endsAt: '2026-12-24T16:00:00Z',
      },
      shown: 'Dec 25',
    },
    {
      zone: 'Asia/Tokyo',
      case: 'a timed event over several days',
      time: {
        kind: 'timed',
        startsAt: '2026-12-24T13:00:00Z',
        endsAt: '2026-12-26T13:00:00Z',
      },
      shown: 'Dec 24',
    },
    {
      zone: 'Asia/Tokyo',
      case: 'an all-day event',
      time: { kind: 'allDay', startDate: '2026-12-24', endDate: '2026-12-25' },
      shown: 'Dec 24',
    },
    {
      zone: 'Asia/Tokyo',
      case: 'an all-day event over several days',
      time: { kind: 'allDay', startDate: '2026-12-24', endDate: '2026-12-28' },
      shown: 'Dec 24',
    },
  ] as const)(
    'shows the day the calendar shows in $zone for $case',
    ({ zone, time, shown }) => {
      process.env.TZ = zone;

      expect(formatStampDate(time)).toBe(shown);
    }
  );
});

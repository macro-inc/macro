process.env.TZ = 'UTC';

import { ThrownResultError } from '@core/util/result';
import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BookingRejectedError } from '../core/booking-error';
import type { BookingReceipt, PublicEvent, PublicProfile } from '../core/types';
import type { BookingSource } from '../primitives/booking-flow';
import { BookingPicker } from './booking-picker';

// The scheduling project has no SVG loader for the combobox's icons, and the
// time zone picker is not under test here.
vi.mock('@app/features/reminders/TimezoneSelect', () => ({
  TimezoneSelect: (props: { value: string }) => <span>{props.value}</span>,
}));

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  return { promise, resolve, reject };
}

const intro: PublicEvent = {
  id: 'event-intro',
  title: 'Intro call',
  slug: 'intro',
  description: 'A short hello.',
  durationMinutes: 30,
  location: '',
  macroCall: false,
  googleMeet: true,
  questions: [
    { id: 'question-topic', label: 'What should we cover?', required: true },
    { id: 'question-notes', label: 'Anything else?', required: false },
  ],
  requiresConfirmation: false,
  mode: 'individual',
};
const review: PublicEvent = {
  id: 'event-review',
  title: 'Design review',
  slug: 'review',
  description: 'An hour on your designs.',
  durationMinutes: 60,
  location: 'Studio 4',
  macroCall: false,
  googleMeet: false,
  questions: [],
  requiresConfirmation: true,
  mode: 'individual',
};
const profile: PublicProfile = {
  id: 'profile-ada',
  name: 'Ada Lovelace',
  description: 'Analytical engines.',
  eventTypes: [intro, review],
};
/** October's days with times: Tuesday the 20th and Thursday the 22nd. */
const october = {
  days: ['2026-10-20', '2026-10-22'],
  bookableThrough: '2027-10-05',
};
const nineAm = {
  startsAt: '2026-10-20T09:00:00Z',
  endsAt: '2026-10-20T09:30:00Z',
};
const receipt: BookingReceipt = {
  booking: {
    id: 'booking-1',
    eventTypeId: 'event-intro',
    title: 'Intro call',
    name: 'Grace Hopper',
    email: 'grace@example.com',
    startsAt: '2026-10-20T09:00:00Z',
    endsAt: '2026-10-20T09:30:00Z',
    timeZone: 'UTC',
    hosts: ['Ada Lovelace'],
    status: 'confirmed',
    attendance: 'unknown',
    rescheduleCount: 0,
    rescheduledAt: null,
    location: 'Google Meet',
    answers: { 'question-topic': 'Compilers' },
  },
  token: 'receipt-token',
  scheduleTimeZone: 'UTC',
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date('2026-10-05T12:00:00Z'));
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const october20 = 'Tuesday, October 20, 2026';
const nineAmLabel = /^9:00\sAM$/;

/** A day once its month's days with times have been read. */
async function openDay(name: string) {
  const day = screen.getByRole<HTMLButtonElement>('gridcell', { name });
  await waitFor(() => expect(day.disabled).toBe(false));
  return day;
}

async function chooseNineAm(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await openDay(october20));
  await user.click(await screen.findByRole('button', { name: nineAmLabel }));
}

async function fillDetails(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByLabelText('Name'), 'Grace Hopper');
  await user.type(screen.getByLabelText('Email address'), 'grace@example.com');
  await user.type(
    screen.getByLabelText('What should we cover? *'),
    'Compilers'
  );
}

describe('BookingPicker', () => {
  it('names a Macro call on the booking page', () => {
    render(() => (
      <BookingPicker
        profile={profile}
        event={{ ...intro, macroCall: true, googleMeet: false }}
        source={{
          days: vi.fn().mockResolvedValue(october),
          slots: vi.fn().mockResolvedValue([]),
          book: vi.fn(),
        }}
        onReceipt={vi.fn()}
      />
    ));
    expect(screen.getByText('Macro call')).toBeTruthy();
    expect(screen.queryByText('Google Meet')).toBeNull();
  });

  it('books the chosen time with the attendee details and hands back the receipt', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn().mockResolvedValue(receipt),
    };
    const onReceipt = vi.fn();
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={onReceipt}
      />
    ));

    expect(screen.getByText('Intro call')).toBeTruthy();
    expect(
      (
        screen.getByRole('gridcell', {
          name: 'Sunday, October 4, 2026',
        }) as HTMLButtonElement
      ).disabled
    ).toBe(true);

    await chooseNineAm(user);
    expect(source.slots).toHaveBeenCalledWith(
      'profile-ada',
      'event-intro',
      '2026-10-20',
      'UTC'
    );
    await fillDetails(user);
    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));

    await waitFor(() => expect(onReceipt).toHaveBeenCalledWith(receipt));
    expect(source.book).toHaveBeenCalledWith('profile-ada', 'event-intro', {
      startsAt: '2026-10-20T09:00:00Z',
      name: 'Grace Hopper',
      email: 'grace@example.com',
      timeZone: 'UTC',
      answers: { 'question-topic': 'Compilers' },
      requestId: expect.any(String),
    });
  });

  it('does not book until the required attendee details are filled', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn().mockResolvedValue(receipt),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    await chooseNineAm(user);

    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));
    await user.type(screen.getByLabelText('Name'), 'Grace Hopper');
    await user.type(
      screen.getByLabelText('Email address'),
      'grace@example.com'
    );
    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));
    expect(source.book).not.toHaveBeenCalled();

    await user.type(
      screen.getByLabelText('What should we cover? *'),
      'Compilers'
    );
    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));
    await waitFor(() => expect(source.book).toHaveBeenCalledTimes(1));
  });

  it('shows availability loading, and retries after it fails', async () => {
    const user = userEvent.setup();
    const pending = deferred<{ startsAt: string; endsAt: string }[]>();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi
        .fn()
        .mockReturnValueOnce(pending.promise)
        .mockResolvedValueOnce([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));

    // The page opens on October 20th, its first day with times.
    await screen.findByRole('heading', { name: 'Available times' });
    expect(screen.getByRole('status').textContent).toBe('Checking calendars…');
    pending.reject(new Error('offline'));
    expect((await screen.findByRole('alert')).textContent).toContain(
      'Availability could not be loaded'
    );

    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(
      await screen.findByRole('button', { name: nineAmLabel })
    ).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('locks the details while booking and lets the guest pick another time after a rejection', async () => {
    const user = userEvent.setup();
    const pending = deferred<BookingReceipt>();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn().mockReturnValue(pending.promise),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    await chooseNineAm(user);
    await fillDetails(user);
    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));

    const busy = screen.getByRole('button', { name: 'Booking…' });
    expect((busy as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByLabelText('Name') as HTMLInputElement).disabled).toBe(
      true
    );

    pending.reject(new BookingRejectedError());
    expect((await screen.findByRole('alert')).textContent).toBe(
      'The request was not accepted. Check your details and refresh availability before trying again.'
    );
    await user.click(
      screen.getByRole('button', { name: '← Choose another time' })
    );
    expect(
      await screen.findByRole('button', { name: nineAmLabel })
    ).toBeTruthy();
  });

  it('finishes a booking whose answer was lost by resending the same request', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi
        .fn()
        .mockRejectedValueOnce(new Error('connection reset'))
        .mockResolvedValueOnce(receipt),
    };
    const onReceipt = vi.fn();
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={onReceipt}
      />
    ));
    await chooseNineAm(user);
    await fillDetails(user);
    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));

    expect(await screen.findByText('Finishing your booking')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(
      (
        screen.getByRole('button', {
          name: 'Finishing booking…',
        }) as HTMLButtonElement
      ).disabled
    ).toBe(true);
    expect(
      (
        screen.getByRole('button', {
          name: '← Choose another time',
        }) as HTMLButtonElement
      ).disabled
    ).toBe(true);

    await waitFor(() => expect(onReceipt).toHaveBeenCalledWith(receipt), {
      timeout: 3000,
    });
    const [first, second] = vi.mocked(source.book).mock.calls;
    expect(second).toEqual(first);
    expect(screen.queryByText('Finishing your booking')).toBeNull();
  });

  it('starts over when the event changes, booking only the event on screen', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn().mockResolvedValue(receipt),
    };
    const [event, setEvent] = createSignal(intro);
    render(() => (
      <BookingPicker
        profile={profile}
        event={event()}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    await chooseNineAm(user);
    expect(screen.getByLabelText('Name')).toBeTruthy();

    setEvent(review);
    expect(screen.queryByLabelText('Name')).toBeNull();
    expect(screen.queryByRole('button', { name: nineAmLabel })).toBeNull();
    expect(screen.getByText('Design review')).toBeTruthy();

    await chooseNineAm(user);
    expect(source.slots).toHaveBeenLastCalledWith(
      'profile-ada',
      'event-review',
      '2026-10-20',
      'UTC'
    );
    await user.type(screen.getByLabelText('Name'), 'Grace Hopper');
    await user.type(
      screen.getByLabelText('Email address'),
      'grace@example.com'
    );
    await user.click(screen.getByRole('button', { name: 'Request booking' }));
    await waitFor(() =>
      expect(source.book).toHaveBeenCalledWith(
        'profile-ada',
        'event-review',
        expect.objectContaining({ answers: {} })
      )
    );
  });

  it('keeps a finishing booking on its own event until it is resolved', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi
        .fn()
        .mockRejectedValueOnce(new Error('connection reset'))
        .mockResolvedValueOnce(receipt),
    };
    const onReceipt = vi.fn();
    const [event, setEvent] = createSignal(intro);
    render(() => (
      <BookingPicker
        profile={profile}
        event={event()}
        source={source}
        onReceipt={onReceipt}
      />
    ));
    await chooseNineAm(user);
    await fillDetails(user);
    await user.click(screen.getByRole('button', { name: 'Confirm booking' }));
    await screen.findByText('Finishing your booking');

    setEvent(review);
    expect(screen.getByText('Intro call')).toBeTruthy();
    expect(screen.queryByText('Design review')).toBeNull();

    await waitFor(() => expect(onReceipt).toHaveBeenCalledWith(receipt), {
      timeout: 3000,
    });
    const [first, second] = vi.mocked(source.book).mock.calls;
    expect(second).toEqual(first);
    expect(second?.[1]).toBe('event-intro');
  });

  it('in preview shows real availability but cannot book', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn().mockResolvedValue(receipt),
    };
    const onReceipt = vi.fn();
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={onReceipt}
        preview
      />
    ));
    await chooseNineAm(user);
    expect(source.slots).toHaveBeenCalledWith(
      'profile-ada',
      'event-intro',
      '2026-10-20',
      'UTC'
    );
    await fillDetails(user);
    const button = screen.getByRole('button', {
      name: 'Booking is off in preview',
    }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    screen
      .getByRole('button', { name: 'Booking is off in preview' })
      .closest('form')
      ?.requestSubmit();
    await Promise.resolve();
    expect(source.book).not.toHaveBeenCalled();
    expect(onReceipt).not.toHaveBeenCalled();
  });

  it('keeps every day closed while the month’s days are read', async () => {
    const month = deferred<typeof october>();
    const source: BookingSource = {
      days: vi.fn().mockReturnValue(month.promise),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));

    expect(screen.getByRole('grid').getAttribute('aria-busy')).toBe('true');
    expect(screen.getByRole('status').textContent).toBe('Checking calendars…');
    expect(
      screen.getByRole<HTMLButtonElement>('gridcell', { name: october20 })
        .disabled
    ).toBe(true);
    month.resolve(october);
    await openDay(october20);
    expect(screen.getByRole('grid').getAttribute('aria-busy')).toBeNull();
  });

  it('disables the days without times and opens on the first day with times', async () => {
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue(october),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));

    const twentieth = await openDay(october20);
    const wednesday = screen.getByRole<HTMLButtonElement>('gridcell', {
      name: 'Wednesday, October 21, 2026',
    });
    expect(wednesday.disabled).toBe(true);
    expect(wednesday.getAttribute('aria-disabled')).toBe('true');
    await waitFor(() =>
      expect(twentieth.getAttribute('aria-selected')).toBe('true')
    );
    expect(source.days).toHaveBeenCalledWith(
      'profile-ada',
      'event-intro',
      '2026-10-01',
      '2026-10-31',
      'UTC'
    );
    expect(source.slots).toHaveBeenCalledWith(
      'profile-ada',
      'event-intro',
      '2026-10-20',
      'UTC'
    );
  });

  it('opens on the next month with times when this one has none', async () => {
    const source: BookingSource = {
      days: vi.fn(async (_profile: string, _event: string, from: string) =>
        from === '2026-11-01'
          ? { days: ['2026-11-03'], bookableThrough: '2027-10-05' }
          : { days: [], bookableThrough: '2027-10-05' }
      ),
      slots: vi.fn().mockResolvedValue([]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));

    expect(await screen.findByText('November 2026')).toBeTruthy();
    const third = await openDay('Tuesday, November 3, 2026');
    await waitFor(() =>
      expect(third.getAttribute('aria-selected')).toBe('true')
    );
    expect(source.slots).toHaveBeenCalledWith(
      'profile-ada',
      'event-intro',
      '2026-11-03',
      'UTC'
    );
  });

  it('says a month has no times and goes to the next month that has', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn(async (_profile: string, _event: string, from: string) => {
        if (from === '2026-10-01') return october;
        if (from === '2026-12-01')
          return { days: ['2026-12-01'], bookableThrough: '2027-10-05' };
        return { days: [], bookableThrough: '2027-10-05' };
      }),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    await openDay(october20);

    await user.click(screen.getByRole('button', { name: 'Next month' }));
    expect(await screen.findByText('No times in November 2026.')).toBeTruthy();
    // October 20th stays chosen, but its times don't show beside November.
    expect(
      screen.queryByRole('heading', { name: 'Available times' })
    ).toBeNull();
    await user.click(
      await screen.findByRole('button', { name: 'Go to December 2026' })
    );

    const first = await openDay('Tuesday, December 1, 2026');
    await waitFor(() => expect(document.activeElement).toBe(first));
    expect(screen.queryByText('No times in November 2026.')).toBeNull();
  });

  it('moves between days with times by keyboard and picks one with Enter', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn().mockResolvedValue({
        days: ['2026-10-14', '2026-10-16', '2026-10-20'],
        bookableThrough: '2027-10-05',
      }),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    const fourteenth = await openDay('Wednesday, October 14, 2026');
    await waitFor(() =>
      expect(fourteenth.getAttribute('aria-selected')).toBe('true')
    );
    expect(
      screen.getAllByRole('gridcell').filter((day) => day.tabIndex === 0)
    ).toEqual([fourteenth]);

    fourteenth.focus();
    await user.keyboard('{ArrowRight}');
    const sixteenth = screen.getByRole('gridcell', {
      name: 'Friday, October 16, 2026',
    });
    expect(document.activeElement).toBe(sixteenth);
    await user.keyboard('{Enter}');

    await waitFor(() =>
      expect(sixteenth.getAttribute('aria-selected')).toBe('true')
    );
    expect(source.slots).toHaveBeenLastCalledWith(
      'profile-ada',
      'event-intro',
      '2026-10-16',
      'UTC'
    );
  });

  it('leaves the keyboard on Next month after Page Down reaches a month without times', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn(async (_profile: string, _event: string, from: string) =>
        from === '2026-10-01'
          ? october
          : { days: [], bookableThrough: '2026-11-30' }
      ),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    const twentieth = await openDay(october20);
    await waitFor(() =>
      expect(twentieth.getAttribute('aria-selected')).toBe('true')
    );

    twentieth.focus();
    await user.keyboard('{PageDown}');

    expect(await screen.findByText('No times in November 2026.')).toBeTruthy();
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Next month' })
    );
  });

  it.each([
    ['a server without the route', 404],
    ['a host’s calendar that can’t vouch for its free time', 503],
  ])(
    'offers every day from today when %s refuses the month (%i), and a picked day reads its times',
    async (_, status) => {
      const user = userEvent.setup();
      const source: BookingSource = {
        days: vi
          .fn()
          .mockRejectedValue(
            new ThrownResultError([
              { code: 'HTTP_ERROR', message: `HTTP error! status: ${status}` },
            ])
          ),
        slots: vi.fn().mockResolvedValue([nineAm]),
        book: vi.fn(),
      };
      render(() => (
        <BookingPicker
          profile={profile}
          event={intro}
          source={source}
          onReceipt={vi.fn()}
        />
      ));

      const wednesday = await openDay('Wednesday, October 21, 2026');
      expect(
        screen.getByRole<HTMLButtonElement>('gridcell', {
          name: 'Sunday, October 4, 2026',
        }).disabled
      ).toBe(true);
      expect(screen.getByRole('grid').getAttribute('aria-busy')).toBeNull();
      expect(screen.queryByRole('alert')).toBeNull();
      expect(
        screen.getByText('Choose a date to see available times.')
      ).toBeTruthy();

      await user.click(wednesday);

      expect(
        await screen.findByRole('button', { name: nineAmLabel })
      ).toBeTruthy();
      expect(source.slots).toHaveBeenCalledWith(
        'profile-ada',
        'event-intro',
        '2026-10-21',
        'UTC'
      );
      expect(source.days).toHaveBeenCalledTimes(1);
    }
  );

  it('gives the keyboard back to the day Page Down reached when that month can’t be read', async () => {
    const user = userEvent.setup();
    const source: BookingSource = {
      days: vi.fn(async (_profile: string, _event: string, from: string) => {
        if (from === '2026-10-01') return october;
        throw new ThrownResultError([
          { code: 'HTTP_ERROR', message: 'HTTP error! status: 404' },
        ]);
      }),
      slots: vi.fn().mockResolvedValue([nineAm]),
      book: vi.fn(),
    };
    render(() => (
      <BookingPicker
        profile={profile}
        event={intro}
        source={source}
        onReceipt={vi.fn()}
      />
    ));
    const twentieth = await openDay(october20);
    await waitFor(() =>
      expect(twentieth.getAttribute('aria-selected')).toBe('true')
    );

    twentieth.focus();
    await user.keyboard('{PageDown}');

    const november20 = await openDay('Friday, November 20, 2026');
    await waitFor(() => expect(document.activeElement).toBe(november20));
  });
});

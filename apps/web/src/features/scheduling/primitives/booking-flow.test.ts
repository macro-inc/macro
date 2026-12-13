import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  BookingRejectedError,
  BookingSettingsError,
  TimeTakenError,
} from '../core/booking-error';
import {
  type BookingReceipt,
  type EventType,
  newEventType,
} from '../core/types';
import { type BookingSource, createBookingFlow } from './booking-flow';
import { createEventEditor } from './create-event-editor';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}
describe('booking flow', () => {
  it('ignores availability that arrives after a newer date was selected', async () => {
    const first = deferred<{ startsAt: string; endsAt: string }[]>();
    const second = deferred<{ startsAt: string; endsAt: string }[]>();
    const source: BookingSource = {
      days: vi.fn(),
      slots: vi
        .fn()
        .mockReturnValueOnce(first.promise)
        .mockReturnValueOnce(second.promise),
      book: vi.fn(),
    };
    const flow = createRoot(() => createBookingFlow(source, 'profile'));
    const old = flow.chooseDate('event', '2026-10-01', 'UTC');
    const current = flow.chooseDate('event', '2026-10-02', 'UTC');
    const slot = {
      startsAt: '2026-10-02T09:00:00Z',
      endsAt: '2026-10-02T09:30:00Z',
    };
    second.resolve([slot]);
    await current;
    first.resolve([]);
    await old;
    expect(flow.slots()).toEqual([slot]);
    expect(flow.loading()).toBe(false);
  });
  it('prevents a second submission while the first is pending', async () => {
    const pending = deferred<BookingReceipt>();
    const book = vi.fn().mockReturnValue(pending.promise);
    const flow = createRoot(() =>
      createBookingFlow({ days: vi.fn(), slots: vi.fn(), book }, 'profile')
    );
    flow.select('2026-10-02T09:00:00Z');
    const details = {
      name: 'Guest',
      email: 'guest@example.com',
      timeZone: 'UTC',
      answers: {},
    };
    const first = flow.submit('event', details);
    await flow.submit('event', details);
    expect(book).toHaveBeenCalledTimes(1);
    pending.resolve({ token: 'token' } as BookingReceipt);
    await first;
  });
});

const DETAILS = {
  name: 'Guest',
  email: 'guest@example.com',
  timeZone: 'UTC',
  answers: {},
};

describe('a booking without an answer', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('resends the same request by itself and holds the time until it is answered', async () => {
    const book = vi
      .fn()
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockResolvedValueOnce({ token: 't' } as BookingReceipt);
    const flow = createRoot(() =>
      createBookingFlow({ days: vi.fn(), slots: vi.fn(), book }, 'profile')
    );
    const start = '2026-10-02T09:00:00Z';
    flow.select(start);
    const submitted = flow.submit('event', DETAILS);
    await vi.advanceTimersByTimeAsync(0);
    expect(flow.finishState()).toBe('resending');
    expect(flow.error()).toBeUndefined();
    flow.back();
    flow.reset();
    flow.select('2026-10-03T10:00:00Z');
    await flow.chooseDate('another-event', '2026-10-03', 'UTC');
    await flow.submit('another-event', {
      ...DETAILS,
      email: 'different@example.com',
    });
    expect(flow.selected()).toBe(start);
    expect(book).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1000);
    await submitted;
    expect(book).toHaveBeenCalledTimes(2);
    expect(book.mock.calls[1]).toEqual(book.mock.calls[0]);
    expect(flow.finishing()).toBe(false);
    expect(flow.receipt()?.token).toBe('t');
  });

  it('says it is taking longer after four unanswered retries and still finishes', async () => {
    const book = vi.fn().mockResolvedValue({ token: 't' } as BookingReceipt);
    for (let i = 0; i < 5; i++)
      book.mockRejectedValueOnce(new TypeError('Failed to fetch'));
    const flow = createRoot(() =>
      createBookingFlow({ days: vi.fn(), slots: vi.fn(), book }, 'profile')
    );
    flow.select('2026-10-02T09:00:00Z');
    const submitted = flow.submit('event', DETAILS);
    await vi.advanceTimersByTimeAsync(1000 + 2000 + 4000);
    expect(book).toHaveBeenCalledTimes(4);
    expect(flow.finishState()).toBe('resending');
    await vi.advanceTimersByTimeAsync(8000);
    expect(book).toHaveBeenCalledTimes(5);
    expect(flow.finishState()).toBe('slow');
    await vi.advanceTimersByTimeAsync(15000);
    await submitted;
    expect(book).toHaveBeenCalledTimes(6);
    expect(flow.finishState()).toBeUndefined();
    expect(flow.receipt()?.token).toBe('t');
  });

  it('stops resending after six unanswered resends until the visitor tries again', async () => {
    const book = vi.fn().mockRejectedValue(new TypeError('Failed to fetch'));
    const flow = createRoot(() =>
      createBookingFlow({ days: vi.fn(), slots: vi.fn(), book }, 'profile')
    );
    const start = '2026-10-02T09:00:00Z';
    flow.select(start);
    const submitted = flow.submit('event', DETAILS);
    await vi.advanceTimersByTimeAsync(
      1000 + 2000 + 4000 + 8000 + 15000 + 15000
    );
    await submitted;
    expect(book).toHaveBeenCalledTimes(7);
    expect(flow.finishState()).toBe('paused');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(book).toHaveBeenCalledTimes(7);
    flow.back();
    expect(flow.selected()).toBe(start);

    book.mockResolvedValueOnce({ token: 't' } as BookingReceipt);
    await flow.submit('event', { ...DETAILS, email: 'different@example.com' });
    expect(book).toHaveBeenCalledTimes(8);
    expect(book.mock.calls[7]).toEqual(book.mock.calls[0]);
    expect(flow.finishState()).toBeUndefined();
    expect(flow.receipt()?.token).toBe('t');
  });

  it('holds a refused automatic resend until the visitor tries again, which settles it', async () => {
    const book = vi
      .fn()
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockRejectedValueOnce(new BookingRejectedError())
      .mockRejectedValueOnce(new BookingRejectedError());
    const flow = createRoot(() =>
      createBookingFlow({ days: vi.fn(), slots: vi.fn(), book }, 'profile')
    );
    const start = '2026-10-02T09:00:00Z';
    flow.select(start);
    const submitted = flow.submit('event', DETAILS);
    await vi.advanceTimersByTimeAsync(1000);
    await submitted;
    // The first send may still be reserving while its resend is refused.
    expect(flow.finishState()).toBe('paused');
    expect(flow.error()).toBeUndefined();
    flow.back();
    expect(flow.selected()).toBe(start);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(book).toHaveBeenCalledTimes(2);

    await flow.submit('event', DETAILS);
    expect(book.mock.calls[2]).toEqual(book.mock.calls[0]);
    expect(flow.finishing()).toBe(false);
    expect(flow.error()).toBe('rejected');
    flow.back();
    expect(flow.selected()).toBeUndefined();
  });

  it('holds an automatic resend refused as taken until Try again, then goes back to the times', async () => {
    const book = vi
      .fn()
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockRejectedValueOnce(new TimeTakenError())
      .mockRejectedValueOnce(new TimeTakenError());
    const slots = vi.fn<BookingSource['slots']>().mockResolvedValue([]);
    const flow = createRoot(() =>
      createBookingFlow({ days: vi.fn(), slots, book }, 'profile')
    );
    await flow.chooseDate('event', '2026-10-02', 'UTC');
    flow.select('2026-10-02T09:00:00Z');
    const submitted = flow.submit('event', DETAILS);
    await vi.advanceTimersByTimeAsync(1000);
    await submitted;
    expect(flow.finishState()).toBe('paused');
    expect(flow.error()).toBeUndefined();
    expect(slots).toHaveBeenCalledTimes(1);

    await flow.submit('event', DETAILS);
    expect(flow.error()).toBe('taken');
    expect(flow.selected()).toBeUndefined();
    await vi.advanceTimersByTimeAsync(0);
    expect(slots).toHaveBeenCalledTimes(2);
  });

  it('takes no one to a receipt that arrives after the page closed', async () => {
    const answer = deferred<BookingReceipt>();
    const { flow, dispose } = createRoot((dispose) => ({
      flow: createBookingFlow(
        {
          days: vi.fn(),
          slots: vi.fn(),
          book: vi.fn().mockReturnValue(answer.promise),
        },
        'profile'
      ),
      dispose,
    }));
    flow.select('2026-10-02T09:00:00Z');
    const submitted = flow.submit('event', DETAILS);
    dispose();
    answer.resolve({ token: 't' } as BookingReceipt);
    await submitted;
    expect(flow.receipt()).toBeUndefined();
  });

  it('stops resending once the page closes', async () => {
    const book = vi.fn().mockRejectedValue(new TypeError('Failed to fetch'));
    const { flow, dispose } = createRoot((dispose) => ({
      flow: createBookingFlow(
        { days: vi.fn(), slots: vi.fn(), book },
        'profile'
      ),
      dispose,
    }));
    flow.select('2026-10-02T09:00:00Z');
    const submitted = flow.submit('event', DETAILS);
    await vi.advanceTimersByTimeAsync(0);
    dispose();
    await vi.advanceTimersByTimeAsync(60_000);
    await submitted;
    expect(book).toHaveBeenCalledTimes(1);
  });
});

it('allows a different time after a definite rejection', async () => {
  const flow = createRoot(() =>
    createBookingFlow(
      {
        days: vi.fn(),
        slots: vi.fn(),
        book: vi.fn().mockRejectedValue(new BookingRejectedError()),
      },
      'profile'
    )
  );
  flow.select('2026-10-02T09:00:00Z');
  await flow.submit('event', {
    name: 'Guest',
    email: 'guest@example.com',
    timeZone: 'UTC',
    answers: {},
  });
  expect(flow.finishing()).toBe(false);
  flow.back();
  expect(flow.selected()).toBeUndefined();
  flow.select('2026-10-02T10:00:00Z');
  expect(flow.selected()).toBe('2026-10-02T10:00:00Z');
});

it('takes the visitor back to the day’s times, read again, when the time was taken', async () => {
  const first = {
    startsAt: '2026-10-02T09:00:00Z',
    endsAt: '2026-10-02T09:30:00Z',
  };
  const second = {
    startsAt: '2026-10-02T10:00:00Z',
    endsAt: '2026-10-02T10:30:00Z',
  };
  const slots = vi
    .fn<BookingSource['slots']>()
    .mockResolvedValueOnce([first, second])
    .mockResolvedValueOnce([second]);
  const flow = createRoot(() =>
    createBookingFlow(
      {
        days: vi.fn(),
        slots,
        book: vi.fn().mockRejectedValue(new TimeTakenError()),
      },
      'profile'
    )
  );
  await flow.chooseDate('event', '2026-10-02', 'UTC');
  flow.select(first.startsAt);
  await flow.submit('event', {
    name: 'Guest',
    email: 'guest@example.com',
    timeZone: 'UTC',
    answers: {},
  });
  expect(flow.error()).toBe('taken');
  expect(flow.selected()).toBeUndefined();
  await vi.waitFor(() => expect(flow.slots()).toEqual([second]));
  expect(slots).toHaveBeenLastCalledWith(
    'profile',
    'event',
    '2026-10-02',
    'UTC'
  );
  expect(flow.error()).toBe('taken');
  flow.select(second.startsAt);
  expect(flow.error()).toBeUndefined();
});

it('keeps a newer day over the reread of a taken time', async () => {
  const reread = deferred<{ startsAt: string; endsAt: string }[]>();
  const newer = [
    { startsAt: '2026-10-03T09:00:00Z', endsAt: '2026-10-03T09:30:00Z' },
  ];
  const slots = vi
    .fn<BookingSource['slots']>()
    .mockResolvedValueOnce([])
    .mockReturnValueOnce(reread.promise)
    .mockResolvedValueOnce(newer);
  const flow = createRoot(() =>
    createBookingFlow(
      {
        days: vi.fn(),
        slots,
        book: vi.fn().mockRejectedValue(new TimeTakenError()),
      },
      'profile'
    )
  );
  await flow.chooseDate('event', '2026-10-02', 'UTC');
  flow.select('2026-10-02T09:00:00Z');
  await flow.submit('event', DETAILS);
  await flow.chooseDate('event', '2026-10-03', 'UTC');
  reread.resolve([
    { startsAt: '2026-10-02T10:00:00Z', endsAt: '2026-10-02T10:30:00Z' },
  ]);
  await reread.promise;
  expect(flow.slots()).toEqual(newer);
  expect(flow.error()).toBeUndefined();
});

it('reads no times for a time taken after the page closed', async () => {
  let refuse!: (error: unknown) => void;
  const answer = new Promise<BookingReceipt>((_, reject) => {
    refuse = reject;
  });
  const slots = vi.fn<BookingSource['slots']>().mockResolvedValue([]);
  const { flow, dispose } = createRoot((dispose) => ({
    flow: createBookingFlow(
      { days: vi.fn(), slots, book: vi.fn().mockReturnValue(answer) },
      'profile'
    ),
    dispose,
  }));
  await flow.chooseDate('event', '2026-10-02', 'UTC');
  flow.select('2026-10-02T09:00:00Z');
  const submitted = flow.submit('event', DETAILS);
  dispose();
  refuse(new TimeTakenError());
  await submitted;
  expect(slots).toHaveBeenCalledTimes(1);
});

describe('a booking page’s months', () => {
  it('opens on the first later month with times, reading no month past the horizon', async () => {
    const days = vi
      .fn<BookingSource['days']>()
      .mockImplementation(async (_profile, _event, from) => ({
        days: from === '2026-11-01' ? ['2026-11-12', '2026-11-13'] : [],
        bookableThrough: '2026-12-15',
      }));
    const flow = createRoot(() =>
      createBookingFlow({ days, slots: vi.fn(), book: vi.fn() }, 'profile')
    );

    expect(await flow.open('event', '2026-10', 'Asia/Tokyo')).toBe(
      '2026-11-12'
    );
    expect(flow.month()).toBe('2026-11');
    expect(flow.monthDays()).toEqual({
      status: 'ready',
      days: ['2026-11-12', '2026-11-13'],
      later: { status: 'none' },
    });
    expect(days).toHaveBeenCalledWith(
      'profile',
      'event',
      '2026-10-01',
      '2026-10-31',
      'Asia/Tokyo'
    );
    expect(days).toHaveBeenCalledWith(
      'profile',
      'event',
      '2026-11-01',
      '2026-11-30',
      'Asia/Tokyo'
    );
  });

  it('stops looking for a later month with times at the horizon', async () => {
    const days = vi
      .fn<BookingSource['days']>()
      .mockResolvedValue({ days: [], bookableThrough: '2026-11-15' });
    const flow = createRoot(() =>
      createBookingFlow({ days, slots: vi.fn(), book: vi.fn() }, 'profile')
    );

    expect(await flow.open('event', '2026-10', 'UTC')).toBeUndefined();
    expect(flow.month()).toBe('2026-10');
    expect(flow.monthDays()).toEqual({
      status: 'ready',
      days: [],
      later: { status: 'none' },
    });
    expect(days.mock.calls.map(([, , from]) => from)).toEqual([
      '2026-10-01',
      '2026-11-01',
    ]);
  });

  it('keeps the month the visitor moved to while the page was still opening', async () => {
    const october = deferred<{ days: string[]; bookableThrough: string }>();
    const days = vi
      .fn<BookingSource['days']>()
      .mockReturnValueOnce(october.promise)
      .mockResolvedValue({
        days: ['2026-12-01'],
        bookableThrough: '2027-10-01',
      });
    const flow = createRoot(() =>
      createBookingFlow({ days, slots: vi.fn(), book: vi.fn() }, 'profile')
    );

    const opening = flow.open('event', '2026-10', 'UTC');
    await flow.showMonth('event', '2026-12', 'UTC');
    october.resolve({ days: ['2026-10-20'], bookableThrough: '2027-10-01' });

    expect(await opening).toBeUndefined();
    expect(flow.month()).toBe('2026-12');
    expect(flow.monthDays()).toEqual({
      status: 'ready',
      days: ['2026-12-01'],
      later: { status: 'none' },
    });
  });

  it('leaves a month whose days can’t be read unknown, without reading it again', async () => {
    const days = vi
      .fn<BookingSource['days']>()
      .mockRejectedValue(new Error('A host’s calendar is unavailable'));
    const flow = createRoot(() =>
      createBookingFlow({ days, slots: vi.fn(), book: vi.fn() }, 'profile')
    );

    expect(await flow.open('event', '2026-10', 'UTC')).toBeUndefined();
    expect(flow.monthDays()).toEqual({ status: 'unknown' });
    expect(days).toHaveBeenCalledTimes(1);
  });
});

it('returns from review to the rejected calendar account and preserves the draft for retry', async () => {
  const event = { ...newEventType('hours', ['host'], false), title: 'Intro' };
  const message = 'Choose a connected calendar';
  const saved: EventType[] = [];
  const editor = createEventEditor({
    event,
    events: () => [],
    missingHosts: () => [],
    accountIssue: () => undefined,
    hasSchedule: () => true,
    createActive: () => true,
    onSave: async (draft) => {
      if (!draft.emailLinkId) {
        throw new BookingSettingsError('bookingCalendar', message);
      }
      saved.push(draft);
    },
  });
  editor.goToStep('review');
  expect(editor.step()).toBe('review');
  await editor.save();
  expect(editor.step()).toBe('location');
  expect(editor.issues()).toEqual([{ field: 'emailLinkId', message }]);
  expect(editor.submitError()).toBe('');
  editor.update('emailLinkId', 'connected');
  expect(editor.issues()).toEqual([]);
  await editor.save();
  expect(saved).toMatchObject([{ title: 'Intro', emailLinkId: 'connected' }]);
});

it('keeps a refusal without a recognized field visible at submission', async () => {
  const editor = createEventEditor({
    event: { ...newEventType('hours', ['host'], false), title: 'Intro' },
    events: () => [],
    missingHosts: () => [],
    accountIssue: () => undefined,
    hasSchedule: () => true,
    createActive: () => true,
    onSave: async () => {
      throw new BookingSettingsError('futureRule', 'Rejected');
    },
  });
  editor.goToStep('review');
  await editor.save();
  expect(editor.step()).toBe('review');
  expect(editor.submitError()).toBe('Rejected');
});

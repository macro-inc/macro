import type { ResultError } from '@core/util/result';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import { schedulingClient } from '@service-email/scheduling';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createComponent, createRoot, untrack } from 'solid-js';
import { expect, it, vi } from 'vitest';
import type { BookingReceipt, PublicProfile } from '../core/types';
import { createBookingFlow } from '../primitives/booking-flow';
import { createPublicBookingSource, createPublicProfileSource } from './public';

vi.mock('@service-email/scheduling', () => ({
  schedulingClient: { book: vi.fn(), profile: vi.fn() },
}));
vi.mock('@queries/client', () => ({ queryClient: {} }));

it('resends an unreadable answer by itself but unlocks rejected requests', async () => {
  vi.useFakeTimers();
  const client = new QueryClient();
  let flow!: ReturnType<typeof createBookingFlow>;
  const dispose = createRoot((dispose) => {
    createComponent(QueryClientProvider, {
      client,
      get children() {
        flow = createBookingFlow(createPublicBookingSource(), 'profile');
        return null;
      },
    });
    return dispose;
  });
  try {
    const receipt: BookingReceipt = {
      token: 'private-token',
      scheduleTimeZone: 'UTC',
      booking: {
        id: 'booking',
        eventTypeId: 'event',
        title: 'Meeting',
        name: 'Guest',
        email: 'guest@example.com',
        startsAt: '2026-10-03T09:00:00Z',
        endsAt: '2026-10-03T09:30:00Z',
        timeZone: 'UTC',
        hosts: ['host'],
        status: 'confirmed',
        attendance: 'unknown',
        rescheduleCount: 0,
        rescheduledAt: null,
        location: '',
        answers: {},
      },
    };
    const book = vi.mocked(schedulingClient.book);
    book
      .mockResolvedValueOnce(ok(JSON.parse('{}')))
      .mockResolvedValueOnce(ok(receipt));
    flow.select(receipt.booking.startsAt);
    const details = {
      name: 'Guest',
      email: 'guest@example.com',
      timeZone: 'UTC',
      answers: {},
    };
    const submitted = flow.submit('event', details);
    await vi.advanceTimersByTimeAsync(0);
    expect(flow.finishing()).toBe(true);
    expect(flow.receipt()).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1000);
    await submitted;
    expect(book.mock.calls[1]).toEqual(book.mock.calls[0]);
    expect(flow.receipt()).toEqual(receipt);
    expect(flow.finishing()).toBe(false);
    for (const status of [413, 422, 429]) {
      flow.reset();
      flow.select(receipt.booking.startsAt);
      book.mockResolvedValueOnce(
        err([{ code: 'HTTP_ERROR', message: `HTTP error! status: ${status}` }])
      );
      await flow.submit('event', details);
      expect(flow.finishing()).toBe(false);
      flow.back();
      expect(flow.selected()).toBeUndefined();
    }
  } finally {
    dispose();
    client.clear();
    vi.useRealTimers();
  }
});

const PROFILE: PublicProfile = {
  id: 'profile',
  name: 'Alex Morgan',
  description: '',
  eventTypes: [],
};

/**
 * Opens a booking page whose first reads fail as given, then answer, and
 * reports what the page has once the reads settle.
 */
async function openBookingPage(failures: ResultError<BaseFetchErrorCode>[]) {
  vi.useFakeTimers();
  const read = vi.mocked(schedulingClient.profile);
  read.mockReset();
  for (const failure of failures) read.mockResolvedValueOnce(err([failure]));
  read.mockResolvedValue(ok({ profile: PROFILE }));
  const client = new QueryClient();
  let source!: ReturnType<typeof createPublicProfileSource>;
  const dispose = createRoot((dispose) => {
    createComponent(QueryClientProvider, {
      client,
      get children() {
        source = untrack(() => createPublicProfileSource(() => 'profile'));
        return null;
      },
    });
    return dispose;
  });
  const settle = async () => {
    await vi.advanceTimersByTimeAsync(10_000);
    return {
      reads: read.mock.calls.length,
      shown: source.profile()?.name,
      failure: source.failure(),
    };
  };
  return {
    settle,
    tryAgain: async () => {
      const retried = source.retry();
      const settled = await settle();
      await retried;
      return settled;
    },
    done: () => {
      dispose();
      client.clear();
      vi.useRealTimers();
    },
  };
}

it.each([
  ['a dropped connection', { code: 'NETWORK_ERROR', message: 'Network error' }],
  ['a server fault', { code: 'SERVER_ERROR', message: 'Internal error' }],
  [
    'a gateway timeout',
    { code: 'HTTP_ERROR', message: 'HTTP error! status: 504' },
  ],
] as [string, ResultError<BaseFetchErrorCode>][])(
  'reads a booking page again after %s',
  async (_, failure) => {
    const page = await openBookingPage([failure]);
    try {
      expect(await page.settle()).toEqual({
        reads: 2,
        shown: 'Alex Morgan',
        failure: undefined,
      });
    } finally {
      page.done();
    }
  }
);

it.each([
  ['a deleted link', { code: 'NOT_FOUND', message: 'Resource not found' }],
  [
    'a malformed link',
    { code: 'HTTP_ERROR', message: 'HTTP error! status: 400' },
  ],
] as [string, ResultError<BaseFetchErrorCode>][])(
  'says at once that %s is unavailable',
  async (_, failure) => {
    const page = await openBookingPage([failure]);
    try {
      expect(await page.settle()).toEqual({
        reads: 1,
        shown: undefined,
        failure: 'invalid-link',
      });
    } finally {
      page.done();
    }
  }
);

it('offers Try again once three retries have not reached the booking page', async () => {
  const outage: ResultError<BaseFetchErrorCode> = {
    code: 'HTTP_ERROR',
    message: 'HTTP error! status: 503',
  };
  const page = await openBookingPage([outage, outage, outage, outage]);
  try {
    expect(await page.settle()).toEqual({
      reads: 4,
      shown: undefined,
      failure: 'unreachable',
    });
    expect(await page.tryAgain()).toEqual({
      reads: 5,
      shown: 'Alex Morgan',
      failure: undefined,
    });
  } finally {
    page.done();
  }
});

it('offers Try again without retrying a rate limit', async () => {
  const page = await openBookingPage([
    { code: 'HTTP_ERROR', message: 'HTTP error! status: 429' },
  ]);
  try {
    expect(await page.settle()).toEqual({
      reads: 1,
      shown: undefined,
      failure: 'unreachable',
    });
  } finally {
    page.done();
  }
});

it('keeps a booking page it has read on screen when a later read fails', async () => {
  const outage: ResultError<BaseFetchErrorCode> = {
    code: 'NETWORK_ERROR',
    message: 'Network error',
  };
  const page = await openBookingPage([]);
  try {
    expect((await page.settle()).shown).toBe('Alex Morgan');
    vi.mocked(schedulingClient.profile).mockResolvedValue(err([outage]));
    expect(await page.tryAgain()).toEqual({
      reads: 5,
      shown: 'Alex Morgan',
      failure: 'unreachable',
    });
  } finally {
    page.done();
  }
});

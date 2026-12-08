import { type ResultError, ThrownResultError } from '@core/util/result';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import { NOOP_SPAN, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { schedulingClient } from '@service-email/scheduling';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createComponent, createRoot, createSignal, untrack } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { RescheduleRefusedError, TimeTakenError } from '../core/booking-error';
import type { BookingReceipt } from '../core/types';
import { createBookingReceiptSource } from './public';

vi.mock('@service-email/scheduling', () => ({
  schedulingClient: {
    receipt: vi.fn(async () => err([{ code: 'NOT_FOUND' }])),
    replacementSlots: vi.fn(),
    reschedule: vi.fn(),
    cancelPublic: vi.fn(),
  },
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

it('does not share pending replacement slots across visitor time zones', async () => {
  const client = new QueryClient();
  let source!: ReturnType<typeof createBookingReceiptSource>;
  const dispose = createRoot((dispose) => {
    createComponent(QueryClientProvider, {
      client,
      get children() {
        source = createBookingReceiptSource(
          () => 'booking',
          () => 'token'
        );
        return null;
      },
    });
    return dispose;
  });
  const tokyo = [
    { startsAt: '2026-10-19T16:00:00Z', endsAt: '2026-10-19T16:30:00Z' },
  ];
  const la = [
    { startsAt: '2026-10-20T16:00:00Z', endsAt: '2026-10-20T16:30:00Z' },
  ];
  const slots = vi.mocked(schedulingClient.replacementSlots);
  slots
    .mockResolvedValueOnce(ok({ slots: tokyo }))
    .mockResolvedValueOnce(ok({ slots: la }));
  try {
    const results = await Promise.all([
      source.replacementSlots('2026-10-20', 'Asia/Tokyo'),
      source.replacementSlots('2026-10-20', 'America/Los_Angeles'),
    ]);
    expect(results).toEqual([tokyo, la]);
    expect(slots.mock.calls).toEqual([
      ['booking', 'token', '2026-10-20', 'Asia/Tokyo'],
      ['booking', 'token', '2026-10-20', 'America/Los_Angeles'],
    ]);
  } finally {
    dispose();
    client.clear();
    queryClient.clear();
  }
});

function mountSource(id: () => string = () => 'booking') {
  const client = new QueryClient();
  let source!: ReturnType<typeof createBookingReceiptSource>;
  const dispose = createRoot((dispose) => {
    createComponent(QueryClientProvider, {
      client,
      get children() {
        // A component body is untracked; the provider reads children tracked.
        source = untrack(() => createBookingReceiptSource(id, () => 'token'));
        return null;
      },
    });
    return dispose;
  });
  return {
    source,
    done: () => {
      dispose();
      client.clear();
      queryClient.clear();
    },
  };
}

const confirmed: BookingReceipt = {
  token: 'token',
  scheduleTimeZone: 'UTC',
  booking: {
    id: 'booking',
    eventTypeId: 'intro',
    title: 'Introduction',
    name: 'Alex Morgan',
    email: 'alex@example.com',
    startsAt: '2026-10-19T16:00:00Z',
    endsAt: '2026-10-19T16:30:00Z',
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

it.each([
  [422, 'the host calendar refusing it', RescheduleRefusedError],
  [409, 'the new time no longer free', TimeTakenError],
  [400, 'an error', ThrownResultError],
] as const)('treats a %i reschedule as %s', async (status, _, refusal) => {
  const { source, done } = mountSource();
  vi.mocked(schedulingClient.reschedule).mockResolvedValueOnce(
    err([
      status === 409
        ? { code: 'CONFLICT', message: 'Resource conflict' }
        : { code: 'HTTP_ERROR', message: `HTTP error! status: ${status}` },
    ])
  );
  try {
    const outcome = source.reschedule('2026-10-19T17:00:00Z');
    await expect(outcome).rejects.toBeInstanceOf(refusal);
  } finally {
    done();
  }
});

it('keeps a cancellation on the receipt when the refresh after it fails', async () => {
  vi.useFakeTimers();
  let failing = false;
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    failing
      ? err([{ code: 'HTTP_ERROR', message: 'HTTP error! status: 503' }])
      : ok(confirmed)
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    ok({ booking: { ...confirmed.booking, status: 'cancelled' } })
  );
  const { source, done } = mountSource();
  try {
    await source.receipt.refetch();
    expect(source.receipt.data?.booking.status).toBe('confirmed');
    failing = true;
    const cancelled = source.cancel();
    await vi.advanceTimersByTimeAsync(10_000);
    await cancelled;
    expect(source.receipt.isError).toBe(true);
    expect(source.receipt.data?.booking.status).toBe('cancelled');
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('reads the receipt back when a cancellation’s response is lost', async () => {
  vi.useFakeTimers();
  let landed = false;
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(
      landed
        ? {
            ...confirmed,
            booking: { ...confirmed.booking, status: 'cancelled' },
          }
        : confirmed
    )
  );
  vi.mocked(schedulingClient.cancelPublic).mockImplementationOnce(async () => {
    landed = true;
    return err([{ code: 'HTTP_ERROR', message: 'HTTP error! status: 504' }]);
  });
  const { source, done } = mountSource();
  try {
    await source.receipt.refetch();
    await vi.advanceTimersByTimeAsync(1000);
    await expect(source.cancel()).resolves.toBeUndefined();
    expect(source.receipt.data?.booking.status).toBe('cancelled');
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'applied' });
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

const TRANSIENT_FAILURES: [string, ResultError<BaseFetchErrorCode>][] = [
  ['a dropped connection', { code: 'NETWORK_ERROR', message: 'Network error' }],
  ['a server fault', { code: 'SERVER_ERROR', message: 'Internal error' }],
  [
    'a gateway timeout',
    { code: 'HTTP_ERROR', message: 'HTTP error! status: 504' },
  ],
];

const REFUSALS: [string, ResultError<BaseFetchErrorCode>][] = [
  ['a missing booking', { code: 'NOT_FOUND', message: 'Resource not found' }],
  ['a refused token', { code: 'FORBIDDEN', message: 'Forbidden' }],
  [
    'a rejected request',
    { code: 'HTTP_ERROR', message: 'HTTP error! status: 400' },
  ],
];

async function readReceiptThrough(
  failures: ResultError<BaseFetchErrorCode>[][]
) {
  vi.useFakeTimers();
  const read = vi.mocked(schedulingClient.receipt);
  read.mockReset();
  for (const failure of failures) read.mockResolvedValueOnce(err(failure));
  read.mockResolvedValue(ok(confirmed));
  const { source, done } = mountSource();
  try {
    await vi.advanceTimersByTimeAsync(10_000);
    return {
      calls: read.mock.calls.length,
      status: source.receipt.data?.booking.status,
      failed: source.receipt.isError,
      failure: source.failure(),
    };
  } finally {
    read.mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
}

it.each(TRANSIENT_FAILURES)(
  'reads the receipt again after %s',
  async (_, failure) => {
    expect(await readReceiptThrough([[failure]])).toEqual({
      calls: 2,
      status: 'confirmed',
      failed: false,
      failure: undefined,
    });
  }
);

it('shows the failure once three retries have not reached the booking', async () => {
  const failure = TRANSIENT_FAILURES[0][1];
  expect(
    await readReceiptThrough([[failure], [failure], [failure], [failure]])
  ).toEqual({
    calls: 4,
    status: undefined,
    failed: true,
    failure: 'unreachable',
  });
});

it.each(REFUSALS)(
  'does not retry %s, and says the link is not valid',
  async (_, failure) => {
    expect(await readReceiptThrough([[failure]])).toEqual({
      calls: 1,
      status: undefined,
      failed: true,
      failure: 'invalid-link',
    });
  }
);

it.each([
  ['a rate limit', { code: 'HTTP_ERROR', message: 'HTTP error! status: 429' }],
  ['an unreadable answer', { code: 'INVALID_JSON', message: 'Invalid JSON' }],
] as [string, ResultError<BaseFetchErrorCode>][])(
  'offers Try again after %s, which the link is not to blame for',
  async (_, failure) => {
    expect(await readReceiptThrough([[failure]])).toEqual({
      calls: 1,
      status: undefined,
      failed: true,
      failure: 'unreachable',
    });
  }
);

function withStatus(status: BookingReceipt['booking']['status']) {
  return { ...confirmed, booking: { ...confirmed.booking, status } };
}

it('follows a cancellation whose answer was lost until the booking settles', async () => {
  vi.useFakeTimers();
  const reads = [confirmed, withStatus('processing'), withStatus('cancelled')];
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(reads.length > 1 ? (reads.shift() ?? confirmed) : reads[0])
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    err([{ code: 'NETWORK_ERROR', message: 'Network error' }])
  );
  const { source, done } = mountSource();
  try {
    await vi.advanceTimersByTimeAsync(1000);
    expect(source.receipt.data?.booking.status).toBe('confirmed');
    await expect(source.cancel()).resolves.toBeUndefined();
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'in-flight' });
    await vi.advanceTimersByTimeAsync(2000);
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'applied' });
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('reads again until it can tell whether a lost cancellation landed', async () => {
  vi.useFakeTimers();
  let online = true;
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    online
      ? ok(confirmed)
      : err([{ code: 'NETWORK_ERROR', message: 'Network error' }])
  );
  vi.mocked(schedulingClient.cancelPublic).mockImplementationOnce(async () => {
    online = false;
    return err([{ code: 'NETWORK_ERROR', message: 'Network error' }]);
  });
  const { source, done } = mountSource();
  try {
    await vi.advanceTimersByTimeAsync(1000);
    const cancelled = source.cancel();
    await vi.advanceTimersByTimeAsync(10_000);
    await expect(cancelled).resolves.toBeUndefined();
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'in-flight' });
    online = true;
    await vi.advanceTimersByTimeAsync(15_000);
    expect(source.change()).toEqual({
      kind: 'cancel',
      progress: 'not-applied',
    });
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('still reports a cancellation the server refused', async () => {
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(confirmed)
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    err([{ code: 'CONFLICT', message: 'Resource conflict' }])
  );
  const { source, done } = mountSource();
  try {
    await source.receipt.refetch();
    await expect(source.cancel()).rejects.toBeInstanceOf(ThrownResultError);
    expect(source.change()).toBeUndefined();
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
  }
});

it('follows a move whose answer was lost to its new time', async () => {
  vi.useFakeTimers();
  const startsAt = '2026-10-19T17:00:00Z';
  const moved = {
    ...confirmed,
    booking: { ...confirmed.booking, startsAt, endsAt: '2026-10-19T17:30:00Z' },
  };
  let landed = false;
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(landed ? moved : confirmed)
  );
  vi.mocked(schedulingClient.reschedule).mockImplementationOnce(async () => {
    landed = true;
    return err([{ code: 'HTTP_ERROR', message: 'HTTP error! status: 504' }]);
  });
  const { source, done } = mountSource();
  try {
    await source.receipt.refetch();
    await vi.advanceTimersByTimeAsync(1000);
    await expect(source.reschedule(startsAt)).resolves.toBeUndefined();
    expect(source.change()).toEqual({ kind: 'move', progress: 'applied' });
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('waits out the settle window before calling a lost cancellation failed', async () => {
  vi.useFakeTimers();
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(confirmed)
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    err([{ code: 'NETWORK_ERROR', message: 'Network error' }])
  );
  const { source, done } = mountSource();
  try {
    await vi.advanceTimersByTimeAsync(1000);
    await expect(source.cancel()).resolves.toBeUndefined();
    // The server may not have written anything yet when the read lands.
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'in-flight' });
    await vi.advanceTimersByTimeAsync(8000);
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'in-flight' });
    await vi.advanceTimersByTimeAsync(4000);
    expect(source.change()).toEqual({
      kind: 'cancel',
      progress: 'not-applied',
    });
    const reads = vi.mocked(schedulingClient.receipt).mock.calls.length;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(vi.mocked(schedulingClient.receipt).mock.calls.length).toBe(reads);
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('follows a lost cancellation the server writes after the first read back', async () => {
  vi.useFakeTimers();
  const reads = [confirmed, confirmed, withStatus('cancelled')];
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(reads.length > 1 ? (reads.shift() ?? confirmed) : reads[0])
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    err([{ code: 'NETWORK_ERROR', message: 'Network error' }])
  );
  const { source, done } = mountSource();
  try {
    await vi.advanceTimersByTimeAsync(1000);
    await expect(source.cancel()).resolves.toBeUndefined();
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'in-flight' });
    await vi.advanceTimersByTimeAsync(2000);
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'applied' });
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('judges a lost change only against the booking it was made on', async () => {
  vi.useFakeTimers();
  const [id, setId] = createSignal('booking');
  vi.mocked(schedulingClient.receipt).mockImplementation(async (bookingId) =>
    ok({ ...confirmed, booking: { ...confirmed.booking, id: bookingId } })
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    err([{ code: 'NETWORK_ERROR', message: 'Network error' }])
  );
  const { source, done } = mountSource(id);
  try {
    await vi.advanceTimersByTimeAsync(1000);
    await expect(source.cancel()).resolves.toBeUndefined();
    expect(source.change()).toEqual({ kind: 'cancel', progress: 'in-flight' });
    setId('other');
    await vi.advanceTimersByTimeAsync(15_000);
    expect(source.receipt.data?.booking.id).toBe('other');
    expect(source.change()).toBeUndefined();
  } finally {
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

it('records how a lost cancellation settled', async () => {
  vi.useFakeTimers();
  const attrs: Record<string, unknown> = {};
  const end = vi.fn();
  const span = vi.spyOn(Telemetry, 'span').mockImplementation(() =>
    Object.assign(Object.create(NOOP_SPAN), {
      setAttr: (name: string, value: unknown) => {
        attrs[name] = value;
      },
      end,
    })
  );
  const reads = [confirmed, withStatus('processing'), withStatus('cancelled')];
  vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
    ok(reads.length > 1 ? (reads.shift() ?? confirmed) : reads[0])
  );
  vi.mocked(schedulingClient.cancelPublic).mockResolvedValueOnce(
    err([{ code: 'NETWORK_ERROR', message: 'Network error' }])
  );
  const { source, done } = mountSource();
  try {
    await vi.advanceTimersByTimeAsync(1000);
    await source.cancel();
    expect(span).toHaveBeenCalledWith('scheduling.receipt.unanswered_change');
    expect(end).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(2000);
    expect(attrs).toEqual({
      'booking.id': 'booking',
      'scheduling.change.kind': 'cancel',
      'scheduling.change.outcome': 'applied',
    });
    expect(end).toHaveBeenCalledOnce();
  } finally {
    span.mockRestore();
    vi.mocked(schedulingClient.receipt).mockImplementation(async () =>
      err([{ code: 'NOT_FOUND', message: 'Not found' }])
    );
    done();
    vi.useRealTimers();
  }
});

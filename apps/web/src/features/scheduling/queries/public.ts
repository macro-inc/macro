import { interfaceLanguage } from '@app/lib/i18n';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { schedulingClient } from '@service-email/scheduling';
import {
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import {
  type ChangeProgress,
  type ChangeStatus,
  changeProgress,
  type UnansweredChange,
} from '../core/booking-change';
import {
  BookingRejectedError,
  type LinkFailure,
  RescheduleRefusedError,
  TimeTakenError,
} from '../core/booking-error';
import type {
  Booking,
  BookingReceipt,
  BookingRequest,
  PublicProfile,
} from '../core/types';
import { schedulingKeys } from './keys';

function validateReceipt(receipt: BookingReceipt): BookingReceipt {
  if (
    !receipt ||
    typeof receipt.booking?.id !== 'string' ||
    !receipt.booking.id ||
    typeof receipt.token !== 'string' ||
    !receipt.token ||
    typeof receipt.scheduleTimeZone !== 'string' ||
    !receipt.scheduleTimeZone
  ) {
    throw new Error(
      'The booking response is incomplete. Retry the original request.'
    );
  }
  return receipt;
}

/**
 * The service answers a booking 409 when the chosen time is no longer free:
 * taken by someone else, or its day full. A reschedule 409 can also mean the
 * booking changed elsewhere, which the receipt read back after it shows.
 */
function timeTaken(error: unknown) {
  return (
    error instanceof ThrownResultError &&
    error.errors.length > 0 &&
    error.errors.every((e) => e.code === 'CONFLICT')
  );
}

function slotsQueryOptions(
  profile: string,
  event: string,
  date: string,
  timeZone: string
) {
  return queryOptions({
    queryKey: schedulingKeys.slots(profile, event, `${date}:${timeZone}`)
      .queryKey,
    staleTime: 0,
    retry: retryTimesRead,
    queryFn: async () =>
      (
        await throwOnErr(() =>
          schedulingClient.slots(profile, event, date, timeZone)
        )
      ).slots,
  });
}

/**
 * A month's days are read again on a later visit only after this long, so
 * paging back and forth spends none of the link's public availability budget.
 * A day that filled up since says it has no times when it is picked. A month
 * that can't be read is not read again: the page offers its days without
 * knowing which have times, and the next month shown asks again.
 */
const DAYS_STALE_MS = 60_000;

function daysQueryOptions(
  profile: string,
  event: string,
  from: string,
  to: string,
  timeZone: string
) {
  return queryOptions({
    queryKey: schedulingKeys.days(profile, event, from, to, timeZone).queryKey,
    staleTime: DAYS_STALE_MS,
    retry: false,
    queryFn: () =>
      throwOnErr(() =>
        schedulingClient.days(profile, event, from, to, timeZone)
      ),
  });
}

/**
 * A processing booking is finishing its calendar write and settles in
 * seconds; a failed one waits on recovery's backoff. After a change's answer
 * was lost, the receipt reads again until the booking settles it.
 */
function receiptRefetchInterval(
  query: { state: { data?: BookingReceipt; dataUpdatedAt: number } },
  change: UnansweredChange | undefined
): number | false {
  const booking = query.state.data?.booking;
  if (booking?.status === 'processing') return 2000;
  if (booking?.status === 'failed' && !booking.abandonedAt) return 5000;
  if (
    change &&
    booking &&
    changeProgress(change, booking, query.state.dataUpdatedAt) === 'in-flight'
  )
    return 2000;
  return false;
}

/**
 * A dropped connection or a server fault can pass, as when the network changes
 * just after booking, and leaves open whether a change reached the booking; a
 * missing booking, a refused token or a refused change cannot.
 */
function isTransientFailure(error: unknown): boolean {
  return (
    error instanceof ThrownResultError &&
    error.errors.some(
      (e) =>
        e.code === 'NETWORK_ERROR' ||
        e.code === 'SERVER_ERROR' ||
        (e.code === 'HTTP_ERROR' && /status: 5\d\d$/.test(e.message ?? ''))
    )
  );
}

/**
 * The server refused the link itself: no booking page has this id, no booking
 * has this id and token, or the id is not one at all. Reading it again cannot
 * help.
 */
function refusesTheLink(error: unknown): boolean {
  return (
    error instanceof ThrownResultError &&
    error.errors.length > 0 &&
    error.errors.every(
      (e) =>
        ['NOT_FOUND', 'FORBIDDEN', 'UNAUTHORIZED', 'GONE'].includes(e.code) ||
        (e.code === 'HTTP_ERROR' && /status: 400$/.test(e.message ?? ''))
    )
  );
}

const LINK_READ_RETRIES = 3;

function retryLinkRead(failureCount: number, error: unknown): boolean {
  return failureCount < LINK_READ_RETRIES && isTransientFailure(error);
}

/**
 * A day's times answer 503 when a host's calendar cannot vouch for its free
 * time: it needs reconnecting, or its sync has fallen behind. Seconds rarely
 * change that, so only the other transient failures are read again.
 */
function retryTimesRead(failureCount: number, error: unknown): boolean {
  return (
    retryLinkRead(failureCount, error) &&
    !(
      error instanceof ThrownResultError &&
      error.errors.some(
        (e) => e.code === 'HTTP_ERROR' && /status: 503$/.test(e.message ?? '')
      )
    )
  );
}

/** Why a link's read failed, once its retries have given up. */
function linkFailure(query: {
  isError: boolean;
  error: unknown;
}): LinkFailure | undefined {
  if (!query.isError) return undefined;
  return refusesTheLink(query.error) ? 'invalid-link' : 'unreachable';
}

function publicProfileQueryOptions(id: string) {
  return queryOptions({
    queryKey: schedulingKeys.publicProfile(id).queryKey,
    queryFn: async () =>
      (await throwOnErr(() => schedulingClient.profile(id))).profile,
    retry: retryLinkRead,
  });
}

export function createPublicProfileSource(id: Accessor<string>) {
  const query = useQuery(() => publicProfileQueryOptions(id()));
  return {
    /** The profile once read, kept on screen through a failed refetch. */
    profile: (): PublicProfile | undefined =>
      query.isPending ? undefined : query.data,
    failure: (): LinkFailure | undefined => linkFailure(query),
    retry: () => query.refetch(),
  };
}

function receiptQueryOptions(
  id: string,
  token: string,
  change: UnansweredChange | undefined
) {
  return queryOptions({
    queryKey: schedulingKeys.receipt(id, token).queryKey,
    queryFn: async () =>
      validateReceipt(
        await throwOnErr(() => schedulingClient.receipt(id, token))
      ),
    retry: retryLinkRead,
    gcTime: 0,
    refetchInterval: (query) => receiptRefetchInterval(query, change),
  });
}

function replacementSlotsQueryOptions(
  id: string,
  token: string,
  date: string,
  timeZone: string
) {
  return queryOptions({
    queryKey: schedulingKeys.replacementSlots(id, token, date, timeZone)
      .queryKey,
    queryFn: async () =>
      (
        await throwOnErr(() =>
          schedulingClient.replacementSlots(id, token, date, timeZone)
        )
      ).slots,
    staleTime: 0,
    gcTime: 0,
    retry: false,
  });
}

export function createPublicBookingSource() {
  const client = useQueryClient();
  const book = useMutation(() => ({
    retry: false,
    mutationFn: async (args: {
      profile: string;
      event: string;
      request: BookingRequest;
    }) => {
      try {
        return validateReceipt(
          await throwOnErr(() =>
            schedulingClient.book(
              args.profile,
              args.event,
              args.request,
              interfaceLanguage()
            )
          )
        );
      } catch (error) {
        if (timeTaken(error)) throw new TimeTakenError();
        if (
          error instanceof ThrownResultError &&
          error.errors.length > 0 &&
          error.errors.every(
            (e) =>
              ['CONFLICT', 'NOT_FOUND', 'UNAUTHORIZED', 'FORBIDDEN'].includes(
                e.code
              ) ||
              (e.code === 'HTTP_ERROR' &&
                /status: (400|413|422|429)$/.test(e.message ?? ''))
          )
        ) {
          throw new BookingRejectedError();
        }
        throw error;
      }
    },
  }));
  return {
    days: (
      profile: string,
      event: string,
      from: string,
      to: string,
      timeZone: string
    ) =>
      client.fetchQuery(daysQueryOptions(profile, event, from, to, timeZone)),
    slots: (profile: string, event: string, date: string, timeZone: string) =>
      client.fetchQuery(slotsQueryOptions(profile, event, date, timeZone)),
    book: (profile: string, event: string, request: BookingRequest) =>
      book.mutateAsync({ profile, event, request }),
  };
}

export function createBookingReceiptSource(
  id: Accessor<string>,
  token: Accessor<string>
) {
  const [lost, setLost] = createSignal<{
    bookingId: string;
    change: UnansweredChange;
  }>();
  // A change belongs to the booking it was made on, not one opened after it.
  const unanswered = () => {
    const current = lost();
    return current?.bookingId === id() ? current.change : undefined;
  };
  const receipt = useQuery(() =>
    receiptQueryOptions(id(), token(), unanswered())
  );
  const client = useQueryClient();
  const receiptKey = () => schedulingKeys.receipt(id(), token()).queryKey;
  // Show the changed booking even if the refresh that follows fails. The key
  // is read before the request, so a route change cannot redirect the write.
  const keep = (key: ReturnType<typeof receiptKey>, booking: Booking) =>
    client.setQueryData(key, (current) =>
      current ? { ...current, booking } : current
    );
  const cancel = useMutation(() => ({
    mutationFn: () =>
      throwOnErr(() => schedulingClient.cancelPublic(id(), token())),
    retry: false,
  }));
  const reschedule = useMutation(() => ({
    mutationFn: async (startsAt: string) => {
      try {
        return await throwOnErr(() =>
          schedulingClient.reschedule(
            id(),
            token(),
            startsAt,
            interfaceLanguage()
          )
        );
      } catch (error) {
        if (timeTaken(error)) throw new TimeTakenError();
        if (
          error instanceof ThrownResultError &&
          error.errors.some(
            (e) =>
              e.code === 'HTTP_ERROR' && /status: 422$/.test(e.message ?? '')
          )
        )
          throw new RescheduleRefusedError();
        throw error;
      }
    },
    retry: false,
  }));
  const change = (): ChangeStatus | undefined => {
    const pending = unanswered();
    const data = receipt.isPending ? undefined : receipt.data;
    if (!pending || !data) return undefined;
    return {
      kind: pending.kind,
      progress: changeProgress(pending, data.booking, receipt.dataUpdatedAt),
    };
  };
  // One span per lost answer, open until the booking settles the change: its
  // duration and outcome show whether the settle window fits the server.
  let lostSpan: Span | undefined;
  const endLostSpan = (
    outcome: Exclude<ChangeProgress, 'in-flight'> | 'superseded' | 'left'
  ) => {
    lostSpan?.setAttr('scheduling.change.outcome', outcome);
    lostSpan?.end();
    lostSpan = undefined;
  };
  const clearLost = () => {
    endLostSpan('superseded');
    setLost(undefined);
  };
  const followLost = (bookingId: string, lostChange: UnansweredChange) => {
    clearLost();
    const span = Telemetry.span('scheduling.receipt.unanswered_change');
    span.setAttr('booking.id', bookingId);
    span.setAttr('scheduling.change.kind', lostChange.kind);
    // Open before the change is followed: a booking can settle it at once.
    lostSpan = span;
    setLost({ bookingId, change: lostChange });
    return span;
  };
  createEffect(
    on(
      () => change()?.progress,
      (progress) => {
        if (progress === 'applied' || progress === 'not-applied')
          endLostSpan(progress);
      }
    )
  );
  onCleanup(() => endLostSpan('left'));
  // A lost response may hide a change that landed: read it back. Only an
  // answer refuses the change; without one the receipt follows the booking.
  const readBack = async (
    error: unknown,
    bookingId: string,
    lostChange: UnansweredChange
  ) => {
    if (!isTransientFailure(error)) {
      await receipt.refetch();
      throw error;
    }
    const span = followLost(bookingId, lostChange);
    await span.run(() => receipt.refetch());
  };
  return {
    receipt,
    failure: (): LinkFailure | undefined => linkFailure(receipt),
    change,
    /** Resolves to the cancelled booking, or nothing when the answer was lost. */
    cancel: async (): Promise<Booking | undefined> => {
      clearLost();
      const key = receiptKey();
      const bookingId = id();
      let booking: Booking;
      try {
        ({ booking } = await cancel.mutateAsync());
      } catch (error) {
        await readBack(error, bookingId, {
          kind: 'cancel',
          lostAt: Date.now(),
        });
        return undefined;
      }
      keep(key, booking);
      await receipt.refetch();
      return booking;
    },
    reschedule: async (startsAt: string) => {
      clearLost();
      const key = receiptKey();
      const bookingId = id();
      let moved: BookingReceipt;
      try {
        moved = await reschedule.mutateAsync(startsAt);
      } catch (error) {
        await readBack(error, bookingId, {
          kind: 'move',
          startsAt,
          lostAt: Date.now(),
        });
        return;
      }
      keep(key, moved.booking);
      await receipt.refetch();
    },
    replacementSlots: (date: string, timeZone: string) =>
      queryClient.fetchQuery(
        replacementSlotsQueryOptions(id(), token(), date, timeZone)
      ),
  };
}

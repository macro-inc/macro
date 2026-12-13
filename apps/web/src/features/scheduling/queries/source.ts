import { getDisplayNameParts, type MacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { schedulingClient } from '@service-email/scheduling';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type { SchedulingSource } from '../context/scheduling-context';
import { BookingSettingsError } from '../core/booking-error';
import { bookingAbandoned } from '../core/booking-list';
import {
  type Booking,
  newDefaultBookingLink,
  newSchedule,
  type SchedulingProfile,
  type SchedulingScope,
} from '../core/types';
import { useLoadedBookingAccounts } from './booking-accounts';
import { schedulingKeys } from './keys';

function schedulingProfileQueryOptions(
  scopeId: string,
  teamId: string | undefined
) {
  return queryOptions({
    queryKey: schedulingKeys.settings(scopeId).queryKey,
    queryFn: async () =>
      (await throwOnErr(() => schedulingClient.settings(teamId))).profile,
    retry: false,
  });
}

const SETTLING_MS = 30_000;
const processingSince = new WeakMap<object, number>();

/**
 * The host's calendar hears of a booking's change before the booking's own
 * status is saved, so a read it prompts can still find the booking processing:
 * read again until it settles, as its receipt does. One still processing after
 * that is stuck until recovery, whose calendar write refreshes the list again,
 * so it is read only once a minute.
 */
function bookingsRefetchInterval(query: {
  state: { data?: Booking[] };
}): number | false {
  if (!query.state.data?.some((booking) => booking.status === 'processing')) {
    processingSince.delete(query);
    return false;
  }
  const since = processingSince.get(query) ?? Date.now();
  processingSince.set(query, since);
  return Date.now() - since < SETTLING_MS ? 2000 : 60_000;
}

/**
 * Starts the user's personal booking page with its default link, once, and
 * publishes the page to its settings query. Run only once the user has a
 * calendar that can take bookings: the service refuses the page before then.
 */
function defaultBookingLinkQueryOptions(scopeId: string, userId: string) {
  return queryOptions({
    queryKey: schedulingKeys.defaultLink(userId).queryKey,
    queryFn: async () => {
      const { profile } = await throwOnErr(() =>
        schedulingClient.settings(undefined)
      );
      const created = await createDefaultBookingLinkIfNeeded(profile, userId);
      const next = created ?? profile;
      queryClient.setQueryData<SchedulingProfile>(
        schedulingKeys.settings(scopeId).queryKey,
        (cached) => (cached && cached.revision > next.revision ? cached : next)
      );
      return created !== null;
    },
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
  });
}

function needsDefaultBookingLink(profile: SchedulingProfile) {
  return profile.revision === 0 && profile.eventTypes.length === 0;
}

function schedulingBookingsQueryOptions(
  scopeId: string,
  teamId: string | undefined,
  from: string,
  to: string
) {
  return queryOptions({
    queryKey: schedulingKeys.bookings(scopeId, from, to).queryKey,
    queryFn: async () =>
      (await throwOnErr(() => schedulingClient.bookings(teamId, { from, to })))
        .bookings,
    retry: false,
    // Calendar refreshes read the list again under open rows and menus.
    reconcile: 'id',
    refetchInterval: bookingsRefetchInterval,
  });
}

function schedulingInsightsQueryOptions(
  scopeId: string,
  teamId: string | undefined,
  from: string,
  to: string
) {
  return queryOptions({
    queryKey: schedulingKeys.insights(scopeId, from, to).queryKey,
    queryFn: async () =>
      (await throwOnErr(() => schedulingClient.bookings(teamId, { from, to })))
        .bookings,
    retry: false,
    staleTime: 0,
  });
}

async function saveBookingProfile(next: SchedulingProfile, teamId?: string) {
  const result = await schedulingClient.save(next, teamId);
  if (result.isOk()) return result.value.profile;
  const [error] = result.error;
  if (error?.status === 400 && error.arg) {
    throw new BookingSettingsError(error.arg, error.message);
  }
  throw new ThrownResultError(result.error);
}

const saveSchedulingProfileOptions = {
  mutationFn: async ({
    next,
    owner,
  }: {
    next: SchedulingProfile;
    owner: SchedulingScope;
  }) => saveBookingProfile(next, owner.teamId),
  onSuccess: (
    data: SchedulingProfile,
    { owner }: { owner: SchedulingScope }
  ) => {
    queryClient.setQueryData(schedulingKeys.settings(owner.id).queryKey, data);
  },
};

const manageBookingOptions = {
  mutationFn: (id: string) => throwOnErr(() => schedulingClient.manage(id)),
};

export function useSchedulingProfileQuery(scope: Accessor<SchedulingScope>) {
  return useQuery(() =>
    schedulingProfileQueryOptions(scope().id, scope().teamId)
  );
}

export function createSchedulingSource(
  scope: Accessor<SchedulingScope>,
  range: Accessor<{ from: string; to: string }>,
  loadBookings: Accessor<boolean> = () => true
): SchedulingSource {
  const profile = useSchedulingProfileQuery(scope);
  const bookings = useQuery(() => ({
    ...schedulingBookingsQueryOptions(
      scope().id,
      scope().teamId,
      range().from,
      range().to
    ),
    enabled: loadBookings(),
  }));
  const save = useMutation(() => saveSchedulingProfileOptions);
  const reload = () => {
    fireAndForget(profile.refetch(), 'scheduling');
    if (loadBookings()) fireAndForget(bookings.refetch(), 'scheduling');
  };
  return {
    profile: () => (profile.isSuccess ? profile.data : undefined),
    bookings: () => (bookings.isPending ? [] : (bookings.data ?? [])),
    loading: () => profile.isPending || (loadBookings() && bookings.isPending),
    // A failed background refresh leaves the bookings it read before on screen.
    error: () =>
      profile.isError ||
      (loadBookings() && bookings.isError && bookings.data === undefined)
        ? profile.isError
          ? 'Calendar scheduling could not be loaded. Check your connection and try again.'
          : 'Bookings could not be loaded. Try a shorter date range or check your connection.'
        : undefined,
    saving: () => save.isPending,
    save: async (next) => {
      await save.mutateAsync({ next, owner: scope() });
    },
    approve: async (id) => {
      await throwOnErr(() => schedulingClient.approve(id));
      await bookings.refetch();
    },
    cancel: async (id) => {
      const { booking } = await throwOnErr(() => schedulingClient.cancel(id));
      await bookings.refetch();
      if (bookingAbandoned(booking))
        throw new Error(
          'The cancellation didn’t reach your calendar. Check its connection and try again.'
        );
    },
    loadInsights: (from, to) => {
      const owner = scope();
      return queryClient.fetchQuery(
        schedulingInsightsQueryOptions(owner.id, owner.teamId, from, to)
      );
    },
    setAttendance: async (id, attendance) => {
      await throwOnErr(() => schedulingClient.setAttendance(id, attendance));
      await bookings.refetch();
      await queryClient.invalidateQueries({
        queryKey: schedulingKeys.insights._def,
      });
    },
    reload,
  };
}

export function useManageBookingMutation() {
  return useMutation(() => manageBookingOptions);
}

async function createDefaultBookingLinkIfNeeded(
  profile: SchedulingProfile,
  userId: string
): Promise<SchedulingProfile | null> {
  if (!needsDefaultBookingLink(profile)) return null;

  const { firstName } = getDisplayNameParts(userId as MacroId);
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const schedule = newSchedule(timeZone);
  const bookingLink = newDefaultBookingLink(schedule.id, userId, firstName);

  const updatedProfile: SchedulingProfile = {
    ...profile,
    schedules: [schedule],
    defaultScheduleId: schedule.id,
    eventTypes: [bookingLink],
  };

  return saveBookingProfile(updatedProfile);
}

/**
 * The user's personal booking page. Its default link is made the first time
 * one of these is mounted after the user has connected a calendar that can
 * take bookings; until then `canTakeBookings` is false and there is no link.
 */
export function usePersonalBookingProfile(userId: Accessor<string>) {
  const accounts = useLoadedBookingAccounts();
  const scopeId = () => userId() || 'me';
  const profile = useQuery(() =>
    schedulingProfileQueryOptions(scopeId(), undefined)
  );
  const setup = useQuery(() => ({
    ...defaultBookingLinkQueryOptions(scopeId(), userId()),
    enabled:
      !!userId() &&
      !!accounts()?.length &&
      profile.isSuccess &&
      needsDefaultBookingLink(profile.data),
  }));
  // The account list can be stale when the last calendar is disconnected.
  // Keep the setup query eligible to retry after reconnecting.
  const calendarError = () =>
    profile.isSuccess &&
    needsDefaultBookingLink(profile.data) &&
    setup.error instanceof BookingSettingsError &&
    setup.error.rule === 'bookingCalendar'
      ? setup.error.message
      : undefined;
  return {
    profile,
    calendarError,
    /** Undefined until the user's calendars load. */
    canTakeBookings: (): boolean | undefined => {
      const loaded = accounts();
      return loaded && loaded.length > 0 && !calendarError();
    },
  };
}

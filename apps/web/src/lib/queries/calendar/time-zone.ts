import { throwOnErr } from '@core/util/result';
import type { SetTimeZoneSettingsBody } from '@service-calendar/generated/schemas/setTimeZoneSettingsBody';
import type { TimeZoneSettings } from '@service-calendar/generated/schemas/timeZoneSettings';
import { emailClient } from '@service-email/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { CALENDAR_TIME_ZONE_MUTATION_KEY, calendarKeys } from './keys';
import {
  type CachedQuerySnapshot,
  isLastPendingSave,
  replaceCachedQuery,
} from './setting-saves';

function calendarTimeZoneQueryOptions(
  userId: string | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: calendarKeys.timeZone(userId ?? '').queryKey,
    queryFn: ({ signal }) =>
      throwOnErr(() => emailClient.getCalendarTimeZone(signal)),
    enabled: Boolean(userId) && enabled,
    staleTime: 60_000,
    refetchOnWindowFocus: true,
  });
}

/** The person's time zone (their setting, else their primary calendar's) and prompt switch. */
export function useCalendarTimeZoneQuery(
  userId: Accessor<string | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => calendarTimeZoneQueryOptions(userId(), enabled()));
}

interface TimeZoneChange extends SetTimeZoneSettingsBody {
  userId: string;
}

/** What the settings read as once `change` is stored. */
function withChange(
  current: TimeZoneSettings,
  change: SetTimeZoneSettingsBody
): TimeZoneSettings {
  return {
    timeZone: change.timeZone
      ? { timeZone: change.timeZone, source: 'setting' }
      : current.timeZone,
    askToUpdate: change.askToUpdate ?? current.askToUpdate,
  };
}

const setTimeZoneMutationOptions = {
  mutationKey: CALENDAR_TIME_ZONE_MUTATION_KEY,
  scope: { id: 'calendar-time-zone' },
  mutationFn: ({ userId: _userId, ...body }: TimeZoneChange) =>
    throwOnErr(() => emailClient.setCalendarTimeZone(body)),
  onMutate: ({ userId, ...body }: TimeZoneChange) =>
    replaceCachedQuery<TimeZoneSettings>(
      calendarKeys.timeZone(userId).queryKey,
      (current) => withChange(current, body)
    ),
  onSuccess: (settings: TimeZoneSettings, { userId }: TimeZoneChange) => {
    if (isLastPendingSave(CALENDAR_TIME_ZONE_MUTATION_KEY))
      queryClient.setQueryData(
        calendarKeys.timeZone(userId).queryKey,
        settings
      );
  },
  onError: (
    _error: unknown,
    { userId }: TimeZoneChange,
    snapshot: CachedQuerySnapshot<TimeZoneSettings> | undefined
  ) => {
    if (!isLastPendingSave(CALENDAR_TIME_ZONE_MUTATION_KEY)) return;
    const queryKey = calendarKeys.timeZone(userId).queryKey;
    if (snapshot?.previous)
      queryClient.setQueryData(queryKey, snapshot.previous);
    // An earlier save that failed meanwhile left its zone in that snapshot.
    return queryClient.invalidateQueries({ queryKey });
  },
};

/** Store the person's zone or prompt switch; the server answers with what it now reads. */
export function useSetCalendarTimeZoneMutation() {
  return useMutation(() => setTimeZoneMutationOptions);
}

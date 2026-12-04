import type { TeamOutOfOfficeItem } from '@service-storage/generated/schemas/teamOutOfOfficeItem';
import { focusManager, type Query, type QueryKey } from '@tanstack/solid-query';
import { queryClient } from '../client';
import {
  AVAILABILITY_CALENDAR_MUTATION_KEY,
  type CalendarOccurrenceQueryRange,
  calendarKeys,
} from './keys';
import { calendarTeamKeys, calendarTeamMutationKeys } from './team-keys';

/** A missed poll may retain data briefly, but a hung request cannot retain it. */
export const TEAM_CALENDAR_MAX_DATA_AGE_MS = 60_000;

function isTeamOutOfOfficeKey(key: QueryKey) {
  return (
    key[0] === calendarKeys.teamOutOfOffice._def[0] &&
    key[1] === calendarKeys.teamOutOfOffice._def[1]
  );
}

function isTeamCalendarKey(key: QueryKey) {
  return key[0] === calendarTeamKeys._def[0] || isTeamOutOfOfficeKey(key);
}

let expiryInstalled = false;
/** Set while the data lease resets a query, so the reset it notifies is told apart. */
let leaseExpiring = false;

/** Start with the first team observer, avoiding work in unrelated app views. */
export function ensureTeamCalendarExpiry() {
  if (expiryInstalled) return;
  expiryInstalled = true;
  const expirations = new Map<
    Query,
    { deadline: number; timer: ReturnType<typeof setTimeout> }
  >();
  queryClient.getQueryCache().subscribe((event) => {
    const query = event.query;
    if (!isTeamCalendarKey(query.queryKey)) return;
    if (!['added', 'updated', 'removed'].includes(event.type)) return;
    const previous = expirations.get(query);
    if (previous) clearTimeout(previous.timer);
    expirations.delete(query);
    if (event.type === 'removed') return;
    const { data, dataUpdatedAt, fetchStatus } = query.state;
    if (data === undefined && fetchStatus === 'idle') return;
    // Fetch/invalidation notifications do not extend an existing lease. Bound
    // initial requests too, so a delayed response cannot install old permissions.
    const deadline =
      data !== undefined
        ? dataUpdatedAt + TEAM_CALENDAR_MAX_DATA_AGE_MS
        : (previous?.deadline ?? Date.now() + TEAM_CALENDAR_MAX_DATA_AGE_MS);
    const timer = setTimeout(
      () => {
        expirations.delete(query);
        // Query.reset cancels its retryer before notifying active observers. A
        // late response cannot restore the expired payload or detached selection.
        leaseExpiring = true;
        try {
          query.reset();
        } finally {
          leaseExpiring = false;
        }
      },
      Math.max(0, deadline - Date.now())
    );
    expirations.set(query, { deadline, timer });
  });
}

/** Session replacement must clear active observers before any new auth fetch. */
export function resetTeamCalendarSession() {
  for (const query of queryClient.getQueryCache().findAll({
    predicate: (query) => isTeamCalendarKey(query.queryKey),
  })) {
    // Do not refetch here: the caller controls the new session's request order.
    query.reset();
  }
}

/**
 * Clear teammates' payloads unless the server excluded OOO changes: a revoked
 * title must disappear even if the refetch fails. The viewer's own team and
 * settings only refetch, so their controls never drop back to loading, and a
 * setting with a save in flight waits for that save to refetch it.
 */
export async function refreshTeamCalendarQueries(options?: {
  outOfOfficeChanged: boolean;
}) {
  const saving = (mutationKey: QueryKey) =>
    queryClient.isMutating({ mutationKey }) > 0;
  await Promise.all([
    options?.outOfOfficeChanged === false
      ? queryClient.invalidateQueries({
          queryKey: calendarKeys.teamOutOfOffice._def,
        })
      : queryClient.resetQueries({
          queryKey: calendarKeys.teamOutOfOffice._def,
        }),
    queryClient.invalidateQueries({
      queryKey: calendarTeamKeys.identity._def,
    }),
    saving(calendarTeamMutationKeys.sharing)
      ? undefined
      : queryClient.invalidateQueries({
          queryKey: calendarTeamKeys.sharing._def,
        }),
    saving(AVAILABILITY_CALENDAR_MUTATION_KEY)
      ? undefined
      : queryClient.invalidateQueries({
          queryKey: calendarKeys.availabilityCalendars._def,
        }),
  ]);
}

export function clearTeamCalendarQueries() {
  resetTeamCalendarSession();
  queryClient.removeQueries({ queryKey: calendarTeamKeys._def });
  queryClient.removeQueries({ queryKey: calendarKeys.teamOutOfOffice._def });
}

/** A reset of team calendar data, and whether only the data lease ran out. */
export interface TeamCalendarReset {
  /**
   * The lease cleared data no refresh renewed in time, as while the page is
   * hidden; every other reset is a failure, a pause or a change of access.
   */
  expired: boolean;
}

/** Calendar selections are detached objects, including OOO agenda selections. */
export function subscribeToTeamCalendarReset(
  onReset: (reset: TeamCalendarReset) => void
) {
  return queryClient.getQueryCache().subscribe((event) => {
    if (!isTeamCalendarKey(event.query.queryKey) || event.type !== 'updated')
      return;
    const { data, fetchStatus } = event.query.state;
    const cleared = event.action.type === 'setState' && data === undefined;
    // Overlay failures retain selection only while the existing data lease is
    // valid. Identity failures, pauses, and explicit resets still close it.
    const failed =
      event.action.type === 'error' &&
      (!isTeamOutOfOfficeKey(event.query.queryKey) || data === undefined);
    if (cleared || failed || fetchStatus === 'paused')
      onReset({ expired: cleared && leaseExpiring });
  });
}

/** One out-of-office answer: the dates it covers and the absences in them. */
export interface TeamOutOfOfficeAnswer {
  range: CalendarOccurrenceQueryRange;
  items: readonly TeamOutOfOfficeItem[];
  /** It landed while the page was hidden, as after a sync in the background. */
  whileHidden: boolean;
}

const isQueryRange = (value: unknown): value is CalendarOccurrenceQueryRange =>
  typeof value === 'object' &&
  value !== null &&
  'start' in value &&
  typeof value.start === 'string' &&
  'end' in value &&
  typeof value.end === 'string' &&
  'startDate' in value &&
  typeof value.startDate === 'string' &&
  'endDate' in value &&
  typeof value.endDate === 'string';

/** Calls `listener` with each out-of-office answer as it lands. */
export function subscribeToTeamOutOfOfficeAnswers(
  listener: (answer: TeamOutOfOfficeAnswer) => void
) {
  return queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== 'updated' || event.action.type !== 'success') return;
    const key = event.query.queryKey;
    if (!isTeamOutOfOfficeKey(key)) return;
    // [scope, name, userId, range, teamId], from calendarKeys.teamOutOfOffice.
    const range = key[3];
    const items: unknown = event.action.data;
    if (isQueryRange(range) && Array.isArray(items))
      listener({ range, items, whileHidden: !focusManager.isFocused() });
  });
}

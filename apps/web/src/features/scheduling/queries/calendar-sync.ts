import { queryClient } from '@queries/client';
import { schedulingKeys } from './keys';

/** Read every open bookings list and insights view again. */
export function invalidateSchedulingBookings(): void {
  queryClient.invalidateQueries({ queryKey: schedulingKeys.bookings._def });
  queryClient.invalidateQueries({ queryKey: schedulingKeys.insights._def });
}

/**
 * A guest's booking, move or cancel writes the host's calendar, which
 * refreshes the viewers of that inbox (`refresh_calendar` `synced`), so their
 * bookings are read again with the calendar.
 */
export function handleSchedulingCalendarRefresh(payload: unknown): void {
  const event =
    typeof payload === 'object' && payload !== null
      ? (payload as { event?: unknown }).event
      : undefined;
  if (event === 'synced') invalidateSchedulingBookings();
}

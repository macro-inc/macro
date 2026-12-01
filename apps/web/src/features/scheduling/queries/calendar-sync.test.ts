import { queryClient } from '@queries/client';
import { afterEach, expect, it, vi } from 'vitest';
import { handleSchedulingCalendarRefresh } from './calendar-sync';
import { schedulingKeys } from './keys';

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

afterEach(() => queryClient.clear());

function seed() {
  const bookings = schedulingKeys.bookings('scope', 'from', 'to').queryKey;
  const insights = schedulingKeys.insights('scope', 'from', 'to').queryKey;
  const settings = schedulingKeys.settings('scope').queryKey;
  queryClient.setQueryData(bookings, []);
  queryClient.setQueryData(insights, []);
  queryClient.setQueryData(settings, {});
  const invalidated = () => ({
    bookings: queryClient.getQueryState(bookings)?.isInvalidated,
    insights: queryClient.getQueryState(insights)?.isInvalidated,
    settings: queryClient.getQueryState(settings)?.isInvalidated,
  });
  return invalidated;
}

it('reads the bookings again when the host’s calendar changed', () => {
  const invalidated = seed();
  handleSchedulingCalendarRefresh({ event: 'synced', link_id: 'link' });
  expect(invalidated()).toEqual({
    bookings: true,
    insights: true,
    settings: false,
  });
});

it.each([
  { event: 'join_request_answered', event_id: 'event' },
  { event: 'team_sharing_changed' },
  undefined,
])('leaves the bookings alone for %o', (payload) => {
  const invalidated = seed();
  handleSchedulingCalendarRefresh(payload);
  expect(invalidated()).toEqual({
    bookings: false,
    insights: false,
    settings: false,
  });
});

import type { CalendarPeriodView } from '@app/features/calendar/types';
import { useParams } from '@app/lib/split-router';
import { usePending } from '@app/observability/flow';
import { calendarSplitRoute } from '@app/routes/routes';
import { withAuth } from '@components/app/split-layout/split-router/app-route-shell';
import { useViewRestoration } from '@components/app/split-layout/view-restoration';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useQueryClient } from '@tanstack/solid-query';
import { type ParentProps, Show } from 'solid-js';
import { createCalendarOpening, Opening } from './calendar-opening';
import { CalendarView } from './calendar-view';
import { CalendarViewSkeleton } from './calendar-view-skeleton';

// The view loads with this module, so preloading the route loads all of it.
export const CalendarRouteView = withAuth(() => {
  useViewRestoration();
  return (
    <CalendarOpening>
      <CalendarView route={calendarSplitRoute} />
    </CalendarOpening>
  );
}, CalendarViewSkeleton);

/** Only the initial touch route mount yields. Paging and view changes stay synchronous. */
function CalendarOpening(props: ParentProps) {
  const native = isNativeMobilePlatform();
  if (!native && !isTouchDevice()) return props.children;
  const params = useParams<{ period: CalendarPeriodView }>();
  const stage = createCalendarOpening(native ? useQueryClient() : undefined);
  usePending('calendar.render', () => stage() !== 'grid');
  return (
    <Opening.Provider value={stage}>
      <Show
        when={stage() !== 'placeholder'}
        fallback={<CalendarViewSkeleton period={params.period} />}
      >
        {props.children}
      </Show>
    </Opening.Provider>
  );
}

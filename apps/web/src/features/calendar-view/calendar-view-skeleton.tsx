import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { getPreferredCalendarPeriodView } from '@app/features/calendar/calendar-preferences';
import { AgendaSkeleton } from '@app/features/calendar/components/agenda/AgendaSkeleton';
import { CalendarGridSkeleton } from '@app/features/calendar/components/CalendarGridSkeleton';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { CalendarMainSkeleton } from './views/CalendarMainSkeleton';
import { MobileCalendarMainSkeleton } from './views/mobile/calendar-main-skeleton';

export function CalendarPeriodSkeleton(props: { period: CalendarPeriodView }) {
  const dayCount = () => {
    if (props.period === 'timeGridDay') return 1;
    if (props.period === 'timeGridThreeDay') return 3;
    return 7;
  };
  return (
    <CalendarGridSkeleton
      dayCount={dayCount()}
      showDayHeader
      showAllDaySlot
      immediate={isTouchDevice() || isNativeMobilePlatform()}
    />
  );
}

/** Calendar loading geometry follows the route or saved period. */
export function CalendarViewSkeleton(props: { period?: CalendarPeriodView }) {
  const period = () => props.period ?? getPreferredCalendarPeriodView();
  const content = () => (
    <div class="flex min-h-0 flex-1 not-touch:m-3 not-touch:overflow-hidden not-touch:rounded-xl not-touch:bg-surface">
      <Show
        when={period() === 'agenda'}
        fallback={<CalendarPeriodSkeleton period={period()} />}
      >
        <AgendaSkeleton
          immediate={isTouchDevice() || isNativeMobilePlatform()}
        />
      </Show>
    </div>
  );
  return (
    <ViewSkeleton.Root
      asidePreferenceKey="calendar"
      aside={{ preserveDuringResize: false }}
    >
      <ViewSkeleton.Sidebar title="Calendar" createLabel="New" />
      <Show
        when={isTouchDevice()}
        fallback={
          <CalendarMainSkeleton date={new Date()} period={period()}>
            {content()}
          </CalendarMainSkeleton>
        }
      >
        <MobileCalendarMainSkeleton>{content()}</MobileCalendarMainSkeleton>
      </Show>
    </ViewSkeleton.Root>
  );
}

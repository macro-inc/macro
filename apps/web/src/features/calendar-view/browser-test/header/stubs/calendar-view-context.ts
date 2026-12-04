import { HEADER_FIXTURE } from '../fixture-state';

export * from '../../../../../features/calendar/components/CalendarViewContext';

export function useCalendarView() {
  return {
    displaySettings: {
      weekStartsOn: 0,
      showWeekends: true,
      get periodView() {
        return HEADER_FIXTURE.view();
      },
    },
  };
}

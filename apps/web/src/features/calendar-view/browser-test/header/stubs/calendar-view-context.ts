export * from '../../../../../features/calendar/components/CalendarViewContext';

export function useCalendarView() {
  return {
    displaySettings: {
      weekStartsOn: 0,
      showWeekends: true,
      periodView: 'dayGridMonth',
    },
  };
}

export * from '../../../../../features/calendar/hooks/use-calendar-occurrence-data';

export function useCalendarOccurrenceData() {
  return { occurrencesQuery: { isSuccess: false }, events: () => [] };
}

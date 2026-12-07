import { HEADER_FIXTURE } from '../fixture-state';

export * from '../../../../../features/calendar/hooks/use-calendar-ui-flag';

export function useCalendarSearchUiFlag() {
  return () => HEADER_FIXTURE.searchEnabled();
}

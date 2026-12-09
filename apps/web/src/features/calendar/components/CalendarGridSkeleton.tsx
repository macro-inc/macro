import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/** Rendering-only placeholder for a loading time-grid calendar. */
export function CalendarGridSkeleton(props: {
  dayCount?: number;
  showDayHeader?: boolean;
  showAllDaySlot?: boolean;
}) {
  return (
    <Skeleton.CalendarGrid
      label={t('calendar.gridLoading')}
      dayCount={props.dayCount}
      showDayHeader={props.showDayHeader}
      showAllDaySlot={props.showAllDaySlot}
      class="bg-surface"
    />
  );
}

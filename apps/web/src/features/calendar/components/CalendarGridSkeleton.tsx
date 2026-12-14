import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/** Rendering-only placeholder for a loading time-grid calendar. */
export function CalendarGridSkeleton(props: {
  dayCount?: number;
  immediate?: boolean;
  showDayHeader?: boolean;
  showAllDaySlot?: boolean;
}) {
  return (
    <Skeleton.CalendarGrid
      label={t('calendar.gridLoading')}
      dayCount={props.dayCount}
      showDayHeader={props.showDayHeader}
      showAllDaySlot={props.showAllDaySlot}
      delay={props.immediate ? 0 : undefined}
      class={props.immediate ? 'bg-surface animate-none!' : 'bg-surface'}
    />
  );
}

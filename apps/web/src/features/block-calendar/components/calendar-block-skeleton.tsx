import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/** The calendar block while its code loads: the time grid. */
export function CalendarBlockSkeleton() {
  return <Skeleton.CalendarGrid label={t('common.loading')} />;
}

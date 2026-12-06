import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/** A public booking page or receipt while it loads: heading, details, slots. */
export function BookingPageSkeleton() {
  return (
    <Skeleton.Root
      label={t('common.loading')}
      class="mx-auto flex w-full max-w-3xl flex-col gap-4 p-12 touch:p-6"
    >
      <Skeleton.Line size="title" width="1/2" />
      <Skeleton.Text lines={2} />
      <Skeleton.Box radius="xl" class="h-80 w-full" />
    </Skeleton.Root>
  );
}

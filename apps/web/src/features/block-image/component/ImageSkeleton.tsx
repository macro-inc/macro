import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';

/** An image file before it loads: a 4:3 frame centered in the pane. */
export function ImageSkeleton() {
  return (
    <Skeleton.Root
      label={t('documentLoading.image')}
      class="flex size-full items-center justify-center p-8"
    >
      <Skeleton.Box aspect="4/3" class="w-full max-w-2xl" />
    </Skeleton.Root>
  );
}

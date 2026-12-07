import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';

/** A video before it loads: a 16:9 frame over its control bar. */
export function VideoSkeleton() {
  return (
    <Skeleton.Root
      label={t('documentLoading.video')}
      class="flex size-full flex-col items-center justify-center gap-3 p-6"
    >
      <Skeleton.Box aspect="16/9" radius="lg" class="w-full max-w-4xl" />
      <Skeleton.Box radius="md" class="h-8 w-full max-w-4xl" />
    </Skeleton.Root>
  );
}

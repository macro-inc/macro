import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';

/** A file with no viewer before it loads: its name line and two actions. */
export function UnknownSkeleton() {
  return (
    <Skeleton.Root
      label={t('documentLoading.file')}
      class="flex size-full flex-col items-center justify-center gap-4 p-4"
    >
      <Skeleton.Line size="lg" width={280} />
      <span class="flex items-center gap-2">
        <Skeleton.Box class="h-8 w-20" />
        <Skeleton.Box class="h-8 w-28" />
      </span>
    </Skeleton.Root>
  );
}

/** A plain-text file before its text renders. */
export function UnknownTextSkeleton() {
  return (
    <Skeleton.Root
      label={t('documentLoading.file')}
      class="flex size-full flex-col gap-4 overflow-hidden p-6"
    >
      <Skeleton.Text lines={5} size="sm" />
      <Skeleton.Text lines={4} size="sm" />
    </Skeleton.Root>
  );
}

import { t } from '@app/lib/i18n';
import { Skeleton, type SkeletonWidth } from '@ui';
import { For } from 'solid-js';

const LINE_WIDTHS: readonly SkeletonWidth[] = [
  '2/5',
  '3/5',
  '1/2',
  '3/4',
  '1/3',
  '2/3',
  '1/4',
  '3/5',
  '4/5',
  '1/2',
  '1/3',
  '2/5',
  '2/3',
  '1/4',
  '3/5',
  '1/2',
];

/** A code file before it loads: a line-number gutter beside ragged lines. */
export function CodeSkeleton() {
  return (
    <Skeleton.Root
      label={t('documentLoading.code')}
      class="flex size-full min-h-0 flex-col overflow-hidden py-2"
    >
      <For each={LINE_WIDTHS}>
        {(width) => (
          <span class="flex items-center gap-4 pr-4 pl-3">
            <Skeleton.Line size="sm" width={16} />
            <Skeleton.Line size="sm" width={width} class="max-w-xl" />
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}

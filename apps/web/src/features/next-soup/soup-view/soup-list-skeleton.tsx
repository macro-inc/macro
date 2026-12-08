import '@entity/composed/ListEntity.css';
import { Skeleton, type SkeletonWidth } from '@ui';
import { For, Show } from 'solid-js';

const TITLE_WIDTHS: readonly SkeletonWidth[] = [
  '3/5',
  '4/5',
  '1/2',
  '2/3',
  '3/4',
  '1/2',
  '4/5',
  '3/5',
];

/**
 * Soup rows at the list's row geometry: icon (avatar on touch), title, and
 * the touch subtitle. `grouped` adds a date-group header bar.
 */
export function SoupListSkeleton(props: {
  label: string;
  count?: number;
  grouped?: boolean;
}) {
  const rows = () =>
    Array.from(
      { length: props.count ?? TITLE_WIDTHS.length },
      (_, index) => TITLE_WIDTHS[index % TITLE_WIDTHS.length]
    );
  return (
    <Skeleton.Root label={props.label} class="soup-list min-w-0 shrink-0">
      <Show when={props.grouped}>
        <div class="soup-row-card flex h-7 items-center px-4 touch:pl-(--soup-row-content-inset)">
          <Skeleton.Line size="xs" width={64} />
        </div>
      </Show>
      <For each={rows()}>
        {(width) => (
          <div class="soup-row-card mx-(--sidebar-gutter) my-(--sidebar-row-gap) flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:mx-(--soup-row-gutter) touch:h-16 touch:gap-3 touch:pr-3 touch:pl-(--soup-row-padding-l)">
            <div class="flex size-(--sidebar-icon-slot) shrink-0 items-center justify-center touch:size-(--soup-inbox-icon-diameter)">
              <Skeleton.Box
                radius="sm"
                class="size-4 touch:size-full touch:rounded-full"
              />
            </div>
            <div class="flex min-w-0 flex-1 flex-col">
              <Skeleton.Line width={width} />
              <Skeleton.Line size="xs" width="4/5" class="hidden touch:flex" />
            </div>
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

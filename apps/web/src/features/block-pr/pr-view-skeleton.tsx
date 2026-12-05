import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { Skeleton } from '@ui/components/Skeleton';
import { PrDetailSkeleton } from './component/PrSkeletons';

/**
 * A pull request page while its code loads: the top bar (name and actions)
 * over the body in its reading column. Shown at once inside the real pane.
 */
export function PrViewSkeleton() {
  return (
    <Skeleton.Root
      label="Loading pull request"
      delay={0}
      class="flex size-full min-h-0 flex-col overflow-hidden bg-panel"
    >
      <span class="flex h-10 shrink-0 items-center justify-between gap-2 px-2 touch:hidden">
        <Skeleton.Breadcrumb />
        <span class="flex items-center gap-2">
          <ViewSkeleton.Control control={2} />
          <ViewSkeleton.Control control="Merge" />
        </span>
      </span>
      <span class="mx-auto block w-full min-w-0 max-w-3xl px-6 pt-12 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1.5rem)]">
        <PrDetailSkeleton />
      </span>
    </Skeleton.Root>
  );
}

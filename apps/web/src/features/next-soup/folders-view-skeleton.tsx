import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { Skeleton } from '@ui/components/Skeleton';

/** Folders while its code loads: the list header and folder rows. */
export function FoldersViewSkeleton() {
  return (
    <Skeleton.Root
      label="Loading folders"
      delay={0}
      class="flex size-full min-h-0 flex-col bg-panel touch:pt-(--mobile-content-inset-top)"
    >
      <span class="flex h-12 shrink-0 items-center gap-2 px-3 touch:hidden">
        <span class="mr-auto text-sm font-semibold text-ink">Folders</span>
        <ViewSkeleton.Control control={2} />
        <ViewSkeleton.Control control={1} />
      </span>
      <Skeleton.List variant="entity" count={10} class="px-2" />
    </Skeleton.Root>
  );
}

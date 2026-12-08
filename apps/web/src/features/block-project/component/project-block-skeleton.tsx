import { SoupListSkeleton } from '@app/features/next-soup/soup-view/soup-list-skeleton';

/** A folder before its contents load, at the soup list's row geometry. */
export function ProjectBlockSkeleton() {
  return (
    <div class="size-full overflow-hidden touch:pt-(--mobile-content-inset-top)">
      <SoupListSkeleton label="Loading folder" count={6} />
    </div>
  );
}

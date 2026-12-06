import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { Skeleton } from '@ui';

/** Notifications while its code loads: the inbox list beside an empty preview. */
export function NotificationsViewSkeleton() {
  return (
    <ViewSkeleton.Root asidePreferenceKey="notifications">
      <ViewSkeleton.Sidebar title="Notifications">
        <Skeleton.List
          label="Loading notifications"
          variant="thread"
          count={8}
          class="mt-3"
        />
      </ViewSkeleton.Sidebar>
      <ViewSkeleton.Main>
        <div class="flex-1" />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}

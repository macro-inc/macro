import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { SoupListSkeleton } from '@app/features/next-soup/soup-view/soup-list-skeleton';

/** Calls while its code loads: the calls sidebar and the call list. */
export function CallsViewSkeleton() {
  return (
    <ViewSkeleton.Root asidePreferenceKey="calls">
      <ViewSkeleton.Sidebar title="Calls" />
      <ViewSkeleton.Main title="Calls" controls={[1, 1]}>
        <SoupListSkeleton label="Loading calls" />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}

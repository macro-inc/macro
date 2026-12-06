import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { SoupListSkeleton } from './soup-list-skeleton';

/** A soup view while its code loads: its header and soup rows, no aside. */
export function SoupViewSkeleton(props: {
  title: string;
  searchPlaceholder?: string;
}) {
  return (
    <ViewSkeleton.Root asidePreferenceKey={props.title} aside={false}>
      <ViewSkeleton.Main
        title={props.title}
        controls={[1, 1]}
        searchPlaceholder={props.searchPlaceholder}
      >
        <SoupListSkeleton label={`Loading ${props.title}`} />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}

export function RecentViewSkeleton() {
  return <SoupViewSkeleton title="Recent" />;
}

export function SearchViewSkeleton() {
  return <SoupViewSkeleton title="Search" searchPlaceholder="Search" />;
}

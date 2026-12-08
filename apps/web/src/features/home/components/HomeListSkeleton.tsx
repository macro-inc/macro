import { SoupListSkeleton } from '@app/features/next-soup/soup-view/soup-list-skeleton';

/** Home's soup rows; a date-group header when grouped, three rows for more. */
export function HomeListSkeleton(props: {
  grouped?: boolean;
  loadingMore?: boolean;
}) {
  return (
    <SoupListSkeleton
      label={props.loadingMore ? 'Loading more Home items' : 'Loading Home'}
      count={props.loadingMore ? 3 : undefined}
      grouped={props.grouped && !props.loadingMore}
    />
  );
}

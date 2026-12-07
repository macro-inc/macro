import { Skeleton } from '@ui/components/Skeleton';

/** The database page before its detail arrives: table tabs, toolbar and grid. */
export function DatabaseBlockSkeleton() {
  return (
    <Skeleton.Table label="Loading database" toolbar class="flex-1 px-3" />
  );
}

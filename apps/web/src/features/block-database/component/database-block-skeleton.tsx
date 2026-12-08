import { TableSkeleton } from '../../database/components/database-load-state';

/** The database page before its detail arrives: table tabs, toolbar and grid. */
export function DatabaseBlockSkeleton() {
  return (
    <TableSkeleton
      label="Loading database"
      toolbar
      contentClass="mx-4 mb-4 mt-1 rounded-xl border border-edge-muted touch:mb-[calc(var(--mobile-content-inset-bottom,0px)+0.5rem)]"
    />
  );
}

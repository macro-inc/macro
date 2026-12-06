import { Skeleton } from '@ui/components/Skeleton';

/** A folder before its contents load: its header and file rows. */
export function ProjectBlockSkeleton() {
  return <Skeleton.Pane label="Loading folder" count={8} />;
}

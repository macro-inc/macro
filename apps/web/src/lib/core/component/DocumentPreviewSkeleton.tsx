import { Skeleton } from '@ui/components/Skeleton';

/** Shared by preview cards and their async boundaries; no document data required. */
export function DocumentPreviewIconSkeleton(props: { label?: string }) {
  return (
    <span
      role={props.label ? 'img' : undefined}
      aria-label={props.label}
      aria-hidden={props.label ? undefined : true}
      class="skeleton block size-4 shrink-0 rounded-full"
    />
  );
}

/** @deprecated Use `Skeleton.Row` from `@ui`. */
export function DocumentPreviewSkeleton() {
  return (
    <Skeleton.Root label="Loading document preview" class="w-full px-3 py-2.5">
      <span class="grid grid-cols-[1rem_minmax(0,1fr)] items-start gap-x-2">
        <span class="pt-0.5">
          <Skeleton.Circle size={4} />
        </span>
        <span class="flex min-w-0 flex-col">
          <Skeleton.Line size="sm" width="3/4" />
          <Skeleton.Line size="sm" width="1/2" />
        </span>
      </span>
    </Skeleton.Root>
  );
}

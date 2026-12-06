import { Skeleton } from '@ui/components/Skeleton';

/**
 * A saved call while its record loads: the recording stage beside the
 * transcript, stacked on narrow panes.
 */
export function CallDetailSkeleton(props: { label: string }) {
  return (
    <Skeleton.Root
      label={props.label}
      class="flex size-full min-h-0 gap-4 overflow-hidden p-4 touch:flex-col touch:pt-(--mobile-content-inset-top)"
    >
      <div class="flex min-w-0 flex-1 flex-col gap-3">
        <Skeleton.Line size="lg" width="1/3" />
        <Skeleton.Box radius="xl" aspect="16/9" class="w-full" />
      </div>
      <div class="flex w-80 shrink-0 flex-col gap-3 touch:w-full">
        <Skeleton.Text lines={3} />
        <Skeleton.Text lines={4} />
        <Skeleton.Text lines={3} />
      </div>
    </Skeleton.Root>
  );
}

/** The call block's loading state, before its code or record arrives. */
export function CallDetailBlockSkeleton() {
  return <CallDetailSkeleton label="Loading call" />;
}

import { ComposerSurface } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';

/**
 * An email thread while it loads, with the same subject and card gutters.
 */
export function EmailThreadSkeleton() {
  return (
    <Skeleton.Root
      label="Loading email"
      class="@container flex size-full flex-col items-center overflow-hidden"
    >
      <div class="macro-message-width macro-message-padding shrink-0 pt-2 pb-8 touch:pt-[calc(var(--mobile-content-inset-top,0px)+2rem)] touch:pb-3">
        <Skeleton.Line size="lg" width="2/5" />
      </div>
      <div class="macro-message-width macro-message-padding shrink-0 pt-4 touch:pt-0 mobile:px-0">
        <ComposerSurface
          as="div"
          class="flex flex-col gap-3 p-4 touch:rounded-lg touch:border touch:border-edge-muted touch:bg-surface-1 mobile:rounded-none mobile:border-0 mobile:border-t mobile:bg-transparent mobile:ring-0 mobile:shadow-none"
        >
          <div class="flex items-center gap-2">
            <Skeleton.Circle size={8} />
            <Skeleton.Line width={144} />
          </div>
          <Skeleton.Text widths={['3/4', '2/3', '2/5']} />
        </ComposerSurface>
      </div>
    </Skeleton.Root>
  );
}

import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { Skeleton } from '@ui';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';

/**
 * A conversation while its target resolves or its messages load: messages
 * anchored to the bottom, as a channel scrolls, above the composer.
 *
 * On touch the loaded composer floats above the dock, replacing the page's New
 * button, so the skeleton holds that spot empty from the first frame and its
 * composer sits where the real one lands. `inPlace` is for a surface whose
 * composer stays in its own layout (a call's panel).
 */
export function ChannelLoading(props: { inPlace?: boolean }) {
  return (
    <Skeleton.Root
      label="Loading conversation"
      class="flex min-h-0 flex-1 flex-col justify-end overflow-hidden pb-3 touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <Show when={!props.inPlace}>
        <FloatRegion region="accessory" />
      </Show>
      <Skeleton.List variant="message" count={4} />
      <div
        class={cn(
          'px-3 pt-2',
          !props.inPlace && 'touch:pb-(--mobile-chrome-gutter)'
        )}
      >
        <Skeleton.Box radius="xl" class="h-24 w-full" />
      </div>
    </Skeleton.Root>
  );
}

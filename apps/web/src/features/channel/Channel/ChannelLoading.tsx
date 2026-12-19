import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { Skeleton } from '@ui';
import { Show } from 'solid-js';

/**
 * A conversation while its target resolves or its messages load: messages
 * anchored to the bottom, as a channel scrolls, above the composer.
 *
 * On touch the loaded composer floats above the dock, replacing the page's New
 * button, so the skeleton takes that spot from the first frame. Its
 * placeholder there has no height but keeps the spacing the floating chrome
 * gives a composer, so the skeleton's composer ends where the real one will.
 * `inPlace` is for a surface whose composer stays in its own layout (a call's
 * panel).
 */
export function ChannelLoading(props: { inPlace?: boolean }) {
  return (
    <Skeleton.Root
      label="Loading conversation"
      class="flex min-h-0 flex-1 flex-col justify-end overflow-hidden pb-3 touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <Show when={!props.inPlace}>
        <FloatRegion region="accessory">
          <div />
        </FloatRegion>
      </Show>
      <Skeleton.List variant="message" count={4} />
      <div class="px-3 pt-2">
        <Skeleton.Box radius="xl" class="h-24 w-full" />
      </div>
    </Skeleton.Root>
  );
}

import { Skeleton } from '@ui';
import { ChannelInputContainer } from '../Input/ChannelInputContainer';

export function ChannelComposerSkeleton(props: { class?: string }) {
  return (
    <ChannelInputContainer class={props.class} holdsPrompts={false}>
      <Skeleton.Root label="Loading composer" class="macro-message-width">
        <Skeleton.Box radius="full" class="h-[48.75px] w-full touch:h-12.5" />
      </Skeleton.Root>
    </ChannelInputContainer>
  );
}

/**
 * A conversation while its target resolves or its messages load: messages
 * anchored to the bottom, as a channel scrolls, above the composer.
 */
export function ChannelLoading(props: { composerClass?: string }) {
  return (
    <Skeleton.Root
      label="Loading conversation"
      class="flex min-h-0 flex-1 flex-col justify-end gap-2 overflow-hidden touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <span class="flex w-full shrink-0 justify-center">
        <Skeleton.List
          variant="channel-message"
          count={3}
          class="macro-message-width"
        />
      </span>
      <ChannelComposerSkeleton class={props.composerClass} />
    </Skeleton.Root>
  );
}

export function ChannelBlockLoading() {
  return (
    <div class="flex h-full min-h-0 flex-col px-2 touch:px-0">
      <ChannelLoading />
    </div>
  );
}

/** Before the route mounts its ChannelDetailLayout body and its gutters. */
export function ChannelDetailLoading() {
  return (
    <div class="flex min-h-0 flex-1 flex-col px-2">
      <ChannelLoading />
    </div>
  );
}

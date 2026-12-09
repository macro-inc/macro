import { type JSX, onCleanup, onMount } from 'solid-js';
import { shouldDismissOnEscape } from './dismiss-guards';

/** A line in place of the creator, clear of touch's floating chrome. */
export function CreatorMessage(props: {
  children: JSX.Element;
  onDismiss: () => void;
  isActive: () => boolean;
}) {
  onMount(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        !shouldDismissOnEscape(event, {
          canDismiss: true,
          isActive: props.isActive(),
        })
      ) {
        return;
      }
      event.preventDefault();
      props.onDismiss();
    };
    document.addEventListener('keydown', onKeyDown);
    onCleanup(() => document.removeEventListener('keydown', onKeyDown));
  });

  return (
    <div class="mx-auto flex max-w-md flex-wrap items-center gap-2 px-5 py-10 text-sm text-ink-muted touch:pt-[calc(var(--mobile-content-inset-top,0px)+2.5rem)]">
      {props.children}
    </div>
  );
}

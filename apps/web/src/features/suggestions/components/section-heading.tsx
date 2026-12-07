import { cn } from '@ui';
import { Show } from 'solid-js';

/** A section's heading over its rows: its name, then how many of them wait. */
export function SectionHeading(props: {
  id: string;
  name: string;
  /** How many of its rows wait on the person, or run; none is not shown. */
  waiting?: number;
  class?: string;
}) {
  return (
    <h2
      id={props.id}
      class={cn(
        'flex items-baseline gap-2 truncate px-4 pb-1.5 text-[15px] leading-6 font-semibold',
        props.class
      )}
    >
      {props.name}
      <Show when={props.waiting}>
        {(waiting) => (
          <span class="font-medium text-ink-disabled" data-suggestion-waiting>
            {waiting()}
          </span>
        )}
      </Show>
    </h2>
  );
}

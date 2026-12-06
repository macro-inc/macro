import { cn } from '@ui';

/** A section's heading over its rows: its name alone. */
export function TopicHeading(props: {
  id: string;
  name: string;
  class?: string;
}) {
  return (
    <h2
      id={props.id}
      class={cn(
        'truncate px-4 pb-1.5 text-[15px] leading-6 font-semibold',
        props.class
      )}
    >
      {props.name}
    </h2>
  );
}

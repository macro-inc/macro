import { cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

/** Placeholders the size of mention rows, for rows still loading. */
export function MentionLoadingRows(props: {
  count: number;
  label: string;
  rowClass?: string;
  /** Keeps the rows' space without drawing them yet. */
  blank?: boolean;
}) {
  return (
    <Skeleton.Root
      label={props.label}
      class={props.blank ? 'invisible' : undefined}
    >
      <For each={Array.from({ length: props.count })}>
        {() => (
          <div
            class={cn(
              'mx-1.5 flex h-7 items-center gap-2 p-1.5 sm:h-8',
              props.rowClass
            )}
          >
            <Skeleton.Box radius="sm" class="size-4" />
            <Skeleton.Line size="sm" width={128} />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

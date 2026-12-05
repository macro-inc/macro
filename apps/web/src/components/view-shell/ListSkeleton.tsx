import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import type { ParentProps } from 'solid-js';

/** @deprecated Use `Skeleton.Root` from `@ui`. */
function Root(props: ParentProps<{ label: string; class?: string }>) {
  return (
    <Skeleton.Root label={props.label} class={props.class}>
      {props.children}
    </Skeleton.Root>
  );
}

/** @deprecated Use `Skeleton.Row` from `@ui`. */
function Row(props: ParentProps<{ class?: string }>) {
  return (
    <div
      class={cn(
        'flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11',
        props.class
      )}
    >
      {props.children}
    </div>
  );
}

/** @deprecated Use `Skeleton.Line` or `Skeleton.Box` from `@ui`. */
function Bar(props: { class?: string }) {
  return (
    <div
      aria-hidden="true"
      class={cn('skeleton h-2.5 rounded-full', props.class)}
    />
  );
}

/**
 * Decorative list geometry; the caller owns loading and pagination state.
 * @deprecated Compatibility shim over `Skeleton` from `@ui`; migrate callers.
 */
export const ListSkeleton = { Root, Row, Bar };

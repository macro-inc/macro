import { cn } from './utils/classname';

/** Mask trailing row content over its surface and translucent state overlay. */
export function RowActionFade(props: {
  surface: string;
  overlay: string;
  class?: string;
}) {
  return (
    <span
      aria-hidden="true"
      class={cn(
        'absolute inset-0 -z-10 [background-image:linear-gradient(var(--row-action-overlay),var(--row-action-overlay)),linear-gradient(var(--row-action-surface),var(--row-action-surface))] [mask-image:linear-gradient(to_right,transparent,black_24px)]',
        props.class
      )}
      style={{
        '--row-action-overlay': props.overlay,
        '--row-action-surface': props.surface,
      }}
    />
  );
}

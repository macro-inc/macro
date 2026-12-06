import type { JSX, ParentProps } from 'solid-js';

/** Desktop icon column stays aligned to the first line of the value. */
export function ComposerRow(
  props: ParentProps<{ icon: JSX.Element; class?: string }>
) {
  return (
    <div class={`flex min-w-0 items-start gap-3 py-0.5 ${props.class ?? ''}`}>
      <span
        aria-hidden="true"
        class="grid h-9 w-5 shrink-0 place-items-center text-ink-muted"
      >
        {props.icon}
      </span>
      <div class="min-w-0 flex-1">{props.children}</div>
    </div>
  );
}

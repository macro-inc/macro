import type { JSX } from 'solid-js';

/**
 * What a compact table shows in place of rows, in one row sized like the
 * rows it stands in for and aligned with their text.
 */
export function CompactTableMessage(props: { children: JSX.Element }) {
  return (
    <div class="flex h-9 items-center gap-2 pr-2 pl-10 text-xs text-ink-muted">
      {props.children}
    </div>
  );
}

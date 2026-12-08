import { type JSX, Show } from 'solid-js';
import { useSidebarPrefs } from './use-sidebar-prefs';

/**
 * A rail button's face: its icon centred in a fixed 40px square, then its
 * label while the rail is expanded. The square sits at the button's left edge
 * in both states, so expanding only adds text beside each icon and never moves
 * it. Overlays (unread dots, badges) position against the square.
 *
 * The negative margin cancels the button's 1px border, so the square starts at
 * the button's outer edge whether the button centres it or starts it left.
 */
export function RailItemFace(props: { label: string; children: JSX.Element }) {
  const { railExpanded } = useSidebarPrefs();

  return (
    <>
      <span class="pointer-events-none relative -mx-px flex size-10 shrink-0 items-center justify-center">
        {props.children}
      </span>
      <Show when={railExpanded()}>
        <span class="min-w-0 truncate pr-3 text-base">{props.label}</span>
      </Show>
    </>
  );
}

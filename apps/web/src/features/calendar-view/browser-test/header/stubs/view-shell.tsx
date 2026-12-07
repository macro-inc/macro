import SidebarIcon from '@icon/system/regular/sidebar-simple.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { HEADER_FIXTURE } from '../fixture-state';

export * from '../../../../../components/view-shell';

export function useViewShell() {
  return {
    aside: {
      isCollapsed: () => HEADER_FIXTURE.sidebarClosed(),
      isOverlay: () => false,
      collapse: () => {},
    },
  };
}

/** What a single split shows here: Show navigation once the sidebar closes. */
export function ViewNavigationControls(props: {
  size?: 'icon-xs' | 'icon-md';
}) {
  return (
    <Show when={HEADER_FIXTURE.sidebarClosed()}>
      <div class="flex min-w-0 shrink-0 items-center gap-0">
        <Button
          aria-label="Show navigation"
          variant="ghost"
          size={props.size ?? 'icon-xs'}
          class="shrink-0"
        >
          <SidebarIcon class="size-4" />
        </Button>
      </div>
    </Show>
  );
}

import { runSplitBack } from '@components/app/split-layout/back-interceptor';
import type {
  SplitHandle,
  SplitState,
} from '@components/app/split-layout/layoutManager';
import { Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';

/**
 * The pane's real mount, without the panel's header and app-wide providers;
 * Back presses the handle the container gives the pane, as the header's does.
 */
export function SplitPanel(props: { split: SplitState; handle: SplitHandle }) {
  return (
    <div class="size-full bg-page">
      <Show when={props.handle.canGoBack()}>
        <button
          type="button"
          aria-label="Back"
          class="absolute top-2 left-2 z-10 p-2"
          onClick={() => runSplitBack(props.handle)}
        >
          ‹
        </button>
      </Show>
      <Show
        when={props.split.mount.kind === 'block'}
        fallback={<p class="p-4 pt-16">List view</p>}
      >
        <Dynamic component={props.split.mount.element} />
      </Show>
    </div>
  );
}

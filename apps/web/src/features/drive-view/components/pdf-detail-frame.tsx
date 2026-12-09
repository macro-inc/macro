import type { JSX, ParentProps } from 'solid-js';
import { Show } from 'solid-js';

/**
 * A PDF file's toolbar row over its viewer. On touch the pane's header floats
 * over the top, so the frame starts below it; the viewer inside would pad for
 * the header again, so it sees no inset.
 */
export function PdfDetailFrame(
  props: ParentProps<{ showToolbar: boolean; toolbar: JSX.Element }>
) {
  return (
    <div class="flex size-full min-h-0 min-w-0 flex-col touch:pt-(--mobile-content-inset-top)">
      <Show when={props.showToolbar}>
        <div class="flex min-h-11 shrink-0 items-center gap-2 border-edge-muted border-b px-2">
          {props.toolbar}
        </div>
      </Show>
      <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden touch:[--mobile-content-inset-top:0px]">
        {props.children}
      </div>
    </div>
  );
}

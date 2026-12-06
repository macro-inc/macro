import { type JSX, Show } from 'solid-js';
import { ComposerCancel } from '../actions/ComposerCancel';
import { ComposerSubmit } from '../actions/ComposerSubmit';

export function DesktopComposerFooter(props: {
  leading?: JSX.Element;
  f3?: boolean;
  onCancel: () => void;
}) {
  return (
    <div
      class={
        props.f3
          ? 'mt-4 flex shrink-0 items-center gap-2 border-t border-divider py-4 pr-4 pl-2'
          : 'flex shrink-0 items-center gap-2 border-t border-divider pt-2.5 pr-3 pb-3.5 pl-2'
      }
    >
      {props.leading}
      <div class="flex-1" />
      <Show
        when={props.f3}
        fallback={
          <>
            <ComposerCancel onCancel={props.onCancel} />
            <ComposerSubmit />
          </>
        }
      >
        <div class="flex items-center gap-1">
          <ComposerCancel f3 onCancel={props.onCancel} />
          <ComposerSubmit f3 />
        </div>
      </Show>
    </div>
  );
}

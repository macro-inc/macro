import { ViewShellReturnToListContext } from '@app/components/view-shell/view-shell-context';
import {
  SplitHeaderScope,
  useSplitHeaderScope,
} from '@components/app/SplitHeaderScope';
import { type JSX, type ParentProps, Show, useContext } from 'solid-js';

/** Collection details need their own measured header; previews already supply one. */
export function PrPageMobileFrame(
  props: ParentProps<{ background?: JSX.Element }>
) {
  const header = useSplitHeaderScope();
  const collection = useContext(ViewShellReturnToListContext);
  // Keep the owned tint above host edge scrims, but below floating header chrome.
  const Content = () => (
    <div class="relative z-2 flex size-full min-h-0 min-w-0 flex-col overflow-hidden bg-panel [--pr-header-inset:var(--mobile-content-inset-top,0px)] @container/pr-page">
      {props.background}
      {props.children}
    </div>
  );
  return (
    <Show when={!header && !!collection} fallback={<Content />}>
      <SplitHeaderScope.Pane>
        <Content />
      </SplitHeaderScope.Pane>
    </Show>
  );
}

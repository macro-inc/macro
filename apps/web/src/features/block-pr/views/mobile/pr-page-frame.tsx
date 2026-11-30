import { ViewShellReturnToListContext } from '@app/components/view-shell/view-shell-context';
import {
  SplitHeaderScope,
  useSplitHeaderScope,
} from '@components/app/SplitHeaderScope';
import { type ParentProps, Show, useContext } from 'solid-js';

/** Collection details need their own measured header; previews already supply one. */
export function PrPageMobileFrame(props: ParentProps) {
  const header = useSplitHeaderScope();
  const collection = useContext(ViewShellReturnToListContext);
  const Content = () => (
    <div class="relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden bg-panel pt-(--mobile-content-inset-top) @container/pr-page">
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

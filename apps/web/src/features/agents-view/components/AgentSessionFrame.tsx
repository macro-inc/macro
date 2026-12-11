import { ChangesSplit } from '@app/features/changes/changes';
import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { type ParentProps, Show } from 'solid-js';

/**
 * A conversation in the Agents view around its Changes split. The touch header
 * floats over the view's frame, outside the split, so it sits in the space the
 * view reserves for it rather than below it.
 */
export function AgentSessionFrame(props: ParentProps) {
  return (
    // Touch shows the session's own header, as a standalone session does at
    // phone width.
    <SplitHeaderScope.Root when={isTouchDevice()}>
      <Show when={isTouchDevice()}>
        <SplitHeaderScope.TopBar />
      </Show>
      <ChangesSplit>{props.children}</ChangesSplit>
    </SplitHeaderScope.Root>
  );
}

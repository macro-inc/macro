import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { MenuItem } from '@core/component/ContextMenu';
import { fireAndForget } from '@core/util/fireAndForget';
import CheckIcon from '@icon/system/regular/check.svg';
import GitForkIcon from '@icon/system/regular/git-fork.svg';
import { Dropdown } from '@ui';
import { Show } from 'solid-js';
import {
  type CloneBrainAgent,
  createCloneBrain,
} from '../primitives/clone-brain';

/** The icon: a check once the command is on the clipboard. */
function CloneBrainIcon(props: { copied: boolean; class: string }) {
  return (
    <Show when={props.copied} fallback={<GitForkIcon class={props.class} />}>
      <CheckIcon class={props.class} />
    </Show>
  );
}

function useCloneBrainItem(agent: () => CloneBrainAgent) {
  const clone = createCloneBrain(agent);
  return {
    ...clone,
    copied: () => clone.state().kind === 'copied',
    busy: () => clone.state().kind === 'copying',
    run: () => fireAndForget(clone.copy(), 'team-agent.clone-brain'),
  };
}

/**
 * Clone brain in a dropdown: the menu stays open so the item can say it
 * copied, and for how long the command works.
 */
export function CloneBrainDropdownItem(props: { agent: CloneBrainAgent }) {
  const item = useCloneBrainItem(() => props.agent);
  return (
    <Dropdown.Item
      closeOnSelect={false}
      disabled={item.busy()}
      onSelect={item.run}
      data-clone-brain={item.state().kind}
    >
      <CloneBrainIcon copied={item.copied()} class="size-4" />
      <span aria-live="polite">{item.label()}</span>
    </Dropdown.Item>
  );
}

/** Clone brain in a context menu (a DM's ⋯), which stays open likewise. */
export function CloneBrainMenuItem(props: { agent: CloneBrainAgent }) {
  const item = useCloneBrainItem(() => props.agent);
  return (
    <MenuItem
      text={<span aria-live="polite">{item.label()}</span>}
      icon={<CloneBrainIcon copied={item.copied()} class="size-4 shrink-0" />}
      closeOnSelect={false}
      disabled={item.busy()}
      onClick={item.run}
    />
  );
}

/** Clone brain in a touch sheet, which stays open likewise. */
export function CloneBrainDrawerItem(props: { agent: CloneBrainAgent }) {
  const item = useCloneBrainItem(() => props.agent);
  return (
    <MobileDrawer.Item
      disabled={item.busy()}
      onClick={item.run}
      data-clone-brain={item.state().kind}
    >
      <CloneBrainIcon copied={item.copied()} class="size-4 shrink-0" />
      <span aria-live="polite">{item.label()}</span>
    </MobileDrawer.Item>
  );
}

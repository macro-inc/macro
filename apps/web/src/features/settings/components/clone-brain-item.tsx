import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { MenuItem } from '@core/component/ContextMenu';
import { fireAndForget } from '@core/util/fireAndForget';
import CheckIcon from '@icon/system/regular/check.svg';
import GitForkIcon from '@icon/system/regular/git-fork.svg';
import { Dropdown } from '@ui';
import { For, Show } from 'solid-js';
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

/**
 * The item's label, as wide as its widest state's: the others sit hidden in
 * the same grid cell, so the menu keeps its width when the label changes.
 */
function CloneBrainLabel(props: { label: string; labels: readonly string[] }) {
  return (
    <span class="grid">
      <span aria-live="polite" class="[grid-area:1/1]">
        {props.label}
      </span>
      <For each={props.labels}>
        {(label) => (
          <span aria-hidden="true" class="invisible [grid-area:1/1]">
            {label}
          </span>
        )}
      </For>
    </span>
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
      <CloneBrainLabel label={item.label()} labels={item.labels()} />
    </Dropdown.Item>
  );
}

/** Clone brain in a context menu (a DM's ⋯), which stays open likewise. */
export function CloneBrainMenuItem(props: { agent: CloneBrainAgent }) {
  const item = useCloneBrainItem(() => props.agent);
  return (
    <MenuItem
      text={<CloneBrainLabel label={item.label()} labels={item.labels()} />}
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
      <CloneBrainLabel label={item.label()} labels={item.labels()} />
    </MobileDrawer.Item>
  );
}

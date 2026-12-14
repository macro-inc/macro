import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import ArrowsClockwiseIcon from '@icon/system/regular/arrows-clockwise.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import GearIcon from '@icon/system/regular/gear.svg';
import KeyIcon from '@icon/system/regular/key.svg';
import LinkBreakIcon from '@icon/system/regular/link-break.svg';
import PencilSimpleIcon from '@icon/system/regular/pencil-simple.svg';
import PowerIcon from '@icon/system/regular/power.svg';
import { Dropdown } from '@ui';
import { For, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';

export type ConnectionMenuIcon =
  | 'disable'
  | 'rename'
  | 'key'
  | 'reconnect'
  | 'disconnect'
  | 'settings'
  | 'external';

export type ConnectionMenuItem = {
  label: string;
  onSelect: () => void;
  disabled?: boolean;
  danger?: boolean;
  icon: ConnectionMenuIcon;
};

function MenuItemIcon(props: { item: ConnectionMenuItem }): JSX.Element {
  return match(props.item.icon)
    .with('disable', () => <PowerIcon class="size-4" />)
    .with('rename', () => <PencilSimpleIcon class="size-4" />)
    .with('key', () => <KeyIcon class="size-4" />)
    .with('reconnect', () => <ArrowsClockwiseIcon class="size-4" />)
    .with('disconnect', () => <LinkBreakIcon class="size-4" />)
    .with('settings', () => <GearIcon class="size-4" />)
    .with('external', () => <ArrowUpRightIcon class="size-4" />)
    .exhaustive();
}

export function ConnectionMore(props: {
  items: ConnectionMenuItem[];
}): JSX.Element {
  return (
    <Show when={props.items.length > 0}>
      <Dropdown>
        <Dropdown.Trigger
          aria-label="More"
          variant="ghost"
          size="icon-md"
          class="text-ink-muted hover:text-ink touch:min-h-11 touch:min-w-11"
        >
          <DotsThreeIcon class="size-5" />
        </Dropdown.Trigger>
        <Dropdown.Content class="w-48">
          <Dropdown.Group>
            <For each={props.items}>
              {(item) => (
                <Dropdown.Item
                  class={
                    item.danger
                      ? 'text-failure data-highlighted:text-failure data-highlighted:bg-failure-bg'
                      : undefined
                  }
                  disabled={item.disabled}
                  onSelect={item.onSelect}
                >
                  <MenuItemIcon item={item} />
                  {item.label}
                </Dropdown.Item>
              )}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );
}

export function ConnectionRowActions(props: {
  primary?: JSX.Element;
  items: ConnectionMenuItem[];
}): JSX.Element {
  return (
    <div class="flex items-center gap-2">
      {props.primary}
      <ConnectionMore items={props.items} />
    </div>
  );
}

import { Dropdown } from '@ui/components/Dropdown';
import { createMemo, For, Show } from 'solid-js';
import { MENU_SPEC } from '../core/specs/menu';
import {
  type ChildOption,
  optionSections,
  readOptions,
} from '../primitives/child-options';
import { defineElement } from '../primitives/define-element';

export function defineMenu() {
  defineElement(MENU_SPEC, ({ props, set, slot, place, emit }) => {
    const sections = createMemo(() => optionSections(readOptions(slot()())));
    const trigger = slot('trigger');
    const choose = (option: ChildOption) =>
      emit('choose', { value: option.value });
    const Item = (itemProps: { option: ChildOption }) => (
      <Dropdown.Item
        disabled={itemProps.option.disabled}
        onSelect={() => choose(itemProps.option)}
      >
        {itemProps.option.label}
      </Dropdown.Item>
    );
    return (
      <Dropdown
        open={props.open}
        onOpenChange={(open) => {
          set('open', open);
          emit('openchange');
        }}
        placement={props.placement ?? 'bottom-start'}
      >
        <Dropdown.Trigger
          variant={props.variant ?? 'secondary'}
          size={props.size ?? 'md'}
          disabled={props.disabled}
          aria-label={trigger().length > 0 ? props.label : undefined}
        >
          {trigger().length > 0 ? place('trigger') : props.label}
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-48 max-w-80">
          <For each={sections()}>
            {(section) => (
              <Dropdown.Group>
                <Show when={section.label}>
                  {(label) => (
                    <Dropdown.GroupLabel>{label()}</Dropdown.GroupLabel>
                  )}
                </Show>
                <For each={section.options}>
                  {(option) => <Item option={option} />}
                </For>
              </Dropdown.Group>
            )}
          </For>
        </Dropdown.Content>
      </Dropdown>
    );
  });
}

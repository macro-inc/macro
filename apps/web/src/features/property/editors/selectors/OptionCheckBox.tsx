import { Checkbox } from '@ui';
import { type Component, Show } from 'solid-js';

/**
 * CheckBox component for property option menus.
 * @param props.checked Show the box as checked or not
 * @param props.multiselect Show the box as a regular-multi-selectable checkbox
 *     or if explicitly false, as a rounded radio button.
 * @param props.visible Draw every row's box as the app's menu checkbox, as in
 *     filter menus, instead of only the checked one's.
 * @returns
 */
export const OptionCheckBox: Component<{
  checked: boolean;
  multiselect?: boolean;
  visible?: boolean;
}> = (props) => {
  return (
    <Checkbox
      checked={props.checked}
      onChange={() => undefined}
      class="shrink-0"
    >
      <Show
        when={props.visible}
        fallback={
          <Checkbox.Control
            class={`size-3.5 bg-transparent border-transparent hover:border-accent data-checked:bg-accent data-checked:border-accent ${
              props.checked ? '' : 'group-hover:not-hover:border-edge-muted'
            } ${props.multiselect === false ? 'rounded-full' : 'rounded-sm'}`}
          />
        }
      >
        <Checkbox.Control />
      </Show>
    </Checkbox>
  );
};

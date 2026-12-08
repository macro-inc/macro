import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { cn, Dropdown, InlineCheckbox, MenuLayer } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { ComposerRowIconSlot, useComposerRowIcon } from '../rows/ComposerRow';
import { composerSelectTriggerClasses } from './ComposerFieldRow';

/**
 * The composer's one choice-field trigger: a value pill, or with `field` a
 * full-width value field that lists several chosen values.
 */
export function ComposerMenuTrigger(
  props: ParentProps<{
    label: string;
    disabled?: boolean;
    field?: boolean;
    describedBy?: string;
    /** A mark before the value, such as a calendar's color. */
    leading?: JSX.Element;
    /** The row's value: it draws the row's icon, which its hover covers. */
    row?: boolean;
  }>
) {
  const icon = props.row ? useComposerRowIcon() : undefined;
  return (
    <Dropdown.Trigger
      variant="value"
      finish="flat"
      size="md"
      // No focus ring: an open menu shows itself; keyboard focus takes the hover fill.
      class={composerSelectTriggerClasses(
        cn(
          'h-9 focus-visible:outline-none keyboard:focus-visible:ring-0 keyboard:popup-open:ring-0 not-touch:not-data-disabled:hover:bg-control not-touch:not-data-disabled:hover:overlay-button-tertiary-hover keyboard:focus-visible:overlay-button-tertiary-hover',
          icon && 'gap-2 -ml-3 w-[calc(100%+--spacing(3))]'
        )
      )}
      fullWidth={props.field}
      disabled={props.disabled}
      aria-label={props.label}
      aria-describedby={props.describedBy}
    >
      <Show when={icon}>
        {(icon) => <ComposerRowIconSlot icon={icon()()} />}
      </Show>
      {props.leading}
      <Show when={props.field} fallback={props.children}>
        <span class="min-w-0 flex-1 truncate text-left">{props.children}</span>
      </Show>
      <CaretDownIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
    </Dropdown.Trigger>
  );
}

/** Menu under a composer field: at least the trigger's width, left aligned. */
export function ComposerMenuContent(props: ParentProps) {
  return (
    <MenuLayer>
      <Dropdown.Content
        onPointerDownOutside={closeMenuWithoutCreatingEvent}
        portalScope="local"
        class="min-w-[max(12rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
      >
        <Dropdown.Group>{props.children}</Dropdown.Group>
      </Dropdown.Content>
    </MenuLayer>
  );
}

/** The chosen item's check at the item's end: the app's accent menu check. */
export function ComposerMenuCheck() {
  return (
    <Dropdown.ItemIndicator class="ml-auto">
      <CheckIcon class="size-3.5 text-accent" />
    </Dropdown.ItemIndicator>
  );
}

/**
 * A multi-choice menu row with the app's checkbox at its start, always
 * shown, as in the filter and display menus.
 */
export function ComposerCheckboxItem(
  props: ParentProps<{
    checked: boolean;
    disabled?: boolean;
    closeOnSelect?: boolean;
    onChange: (checked: boolean) => void;
  }>
) {
  return (
    <Dropdown.CheckboxItem
      checked={props.checked}
      disabled={props.disabled}
      closeOnSelect={props.closeOnSelect}
      onChange={props.onChange}
      indicator={
        <span
          aria-hidden="true"
          class="-my-1.5 -ml-2 inline-flex self-stretch items-center pl-2 pr-1"
        >
          <InlineCheckbox checked={props.checked} />
        </span>
      }
    >
      {props.children}
    </Dropdown.CheckboxItem>
  );
}

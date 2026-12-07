import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { cn, Dropdown, InlineCheckbox, MenuLayer } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { composerSelectTriggerClasses } from './ComposerFieldRow';

/**
 * The composer's one choice-field trigger: a value pill; with `field` a
 * full-width value field that lists several chosen values; with `compact` a
 * row's value sized to it, with no fill until it's hovered, pressed or open.
 */
export function ComposerMenuTrigger(
  props: ParentProps<{
    label: string;
    disabled?: boolean;
    field?: boolean;
    compact?: boolean;
    describedBy?: string;
    /** A mark before the value, such as a calendar's color. */
    leading?: JSX.Element;
  }>
) {
  return (
    <Dropdown.Trigger
      variant={props.compact ? 'row' : 'value'}
      finish="flat"
      size="md"
      // No focus ring: an open menu shows itself; keyboard focus takes the hover fill.
      class={composerSelectTriggerClasses(
        cn(
          'h-9 focus-visible:outline-none keyboard:focus-visible:ring-0 keyboard:popup-open:ring-0',
          props.compact
            ? 'max-w-full self-start justify-start gap-2'
            : 'not-touch:not-data-disabled:hover:bg-control not-touch:not-data-disabled:hover:overlay-button-tertiary-hover keyboard:focus-visible:overlay-button-tertiary-hover'
        )
      )}
      fullWidth={props.field}
      disabled={props.disabled}
      aria-label={props.label}
      aria-describedby={props.describedBy}
    >
      {props.leading}
      <Show when={props.field || props.compact} fallback={props.children}>
        <span class={cn('min-w-0 truncate text-left', props.field && 'flex-1')}>
          {props.children}
        </span>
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

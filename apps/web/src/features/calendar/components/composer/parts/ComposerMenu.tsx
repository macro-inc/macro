import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Dropdown, MenuLayer } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';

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
  }>
) {
  return (
    <Dropdown.Trigger
      variant="value"
      finish="flat"
      size={props.field ? 'select' : 'md'}
      fullWidth={props.field}
      class="h-9"
      disabled={props.disabled}
      aria-label={props.label}
      aria-describedby={props.describedBy}
    >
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

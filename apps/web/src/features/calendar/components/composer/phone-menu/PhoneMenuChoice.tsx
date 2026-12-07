import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import CheckIcon from '@icon/system/regular/check.svg';
import type { JSX } from 'solid-js';
import { Show } from 'solid-js';

/**
 * One choice in a phone sheet, as the app's drawer options are
 * (`MobileFilterDrawer.Option`): the drawer row, tinted with an ink check
 * when chosen, at the sheet rows' text size.
 */
export function PhoneMenuChoice(props: {
  label: string;
  detail?: string;
  icon?: JSX.Element;
  status?: JSX.Element;
  selected?: boolean;
  disabled?: boolean;
  onChoose: () => void;
}) {
  return (
    <MobileDrawer.Item
      class="text-base"
      aria-pressed={props.selected}
      disabled={props.disabled}
      onPointerDown={(event) => event.preventDefault()}
      onMouseDown={(event) => event.preventDefault()}
      onClick={props.onChoose}
    >
      {props.icon}
      <span class="min-w-0 flex-1 whitespace-normal">
        <span class="block">{props.label}</span>
        <Show when={props.detail}>
          <span class="block text-xs text-ink-muted">{props.detail}</span>
        </Show>
      </span>
      {props.status}
      <span class="flex size-5 shrink-0 items-center justify-center">
        <Show when={props.selected}>
          <CheckIcon class="size-4 text-ink" />
        </Show>
      </span>
    </MobileDrawer.Item>
  );
}

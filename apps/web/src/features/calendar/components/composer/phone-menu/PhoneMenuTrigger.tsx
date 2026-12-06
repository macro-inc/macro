import { SheetRow } from '@components/app/mobile/SheetRow';
import CaretIcon from '@icon/system/regular/caret-down.svg';
import { Button } from '@ui';
import { createUniqueId, type JSX } from 'solid-js';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import type { PhoneMenuId } from '../../../primitives/phone-menu-pattern';

export interface PhoneMenuTriggerProps {
  menu: PhoneMenuId;
  title: string;
  value: JSX.Element;
  icon?: JSX.Element;
  disabled?: boolean;
  placeholder?: boolean;
  onOpen?: () => void;
}
export function PhoneMenuTrigger(props: PhoneMenuTriggerProps) {
  const menus = usePhoneComposerMenu();
  const valueId = createUniqueId();
  const opened = () =>
    menus.when.state.active === props.menu && !props.disabled;
  return (
    <SheetRow icon={props.icon}>
      <Button
        variant="value"
        finish="flat"
        size="select"
        class="h-9 focus-visible:outline-none keyboard:focus-visible:ring-0 keyboard:popup-open:ring-0 not-touch:not-data-disabled:hover:bg-control not-touch:not-data-disabled:hover:overlay-button-tertiary-hover keyboard:focus-visible:overlay-button-tertiary-hover"
        fullWidth
        aria-label={props.title}
        aria-describedby={valueId}
        aria-expanded={opened()}
        disabled={props.disabled}
        onPointerDown={(event) => {
          if (props.menu === 'people' || props.menu === 'time-zone')
            event.preventDefault();
        }}
        onMouseDown={(event) => {
          if (props.menu === 'people' || props.menu === 'time-zone')
            event.preventDefault();
        }}
        onClick={(event) => {
          props.onOpen?.();
          menus.open(props.menu, event.currentTarget);
        }}
      >
        <span
          id={valueId}
          class="min-w-0 flex-1 truncate text-left"
          classList={{ 'text-ink-extra-muted': props.placeholder }}
        >
          {props.value}
        </span>
        <CaretIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
      </Button>
    </SheetRow>
  );
}

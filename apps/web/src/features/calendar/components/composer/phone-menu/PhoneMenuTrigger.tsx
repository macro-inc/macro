import { PhoneInlineTrigger } from '@components/app/mobile/PhoneInlineTrigger';
import type { JSX } from 'solid-js';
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
  return (
    <PhoneInlineTrigger
      {...props}
      opened={menus.when.state.active === props.menu && !props.disabled}
      preserveFocus={props.menu === 'people' || props.menu === 'time-zone'}
      onClick={(button) => {
        props.onOpen?.();
        menus.open(props.menu, button);
      }}
    />
  );
}

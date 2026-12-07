import { Hotkey } from '@ui/components/Hotkey';
import { HOTKEY_SPEC } from '../core/specs/hotkey';
import { defineElement } from '../primitives/define-element';

export function defineHotkey() {
  defineElement(HOTKEY_SPEC, ({ props }) => (
    <Hotkey
      shortcut={props.shortcut}
      theme={props.theme}
      showPlus={props.showPlus}
      lowercase={props.lowercase}
    />
  ));
}

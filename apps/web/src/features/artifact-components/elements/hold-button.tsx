import { HoldButton } from '@ui/components/HoldButton';
import { HOLD_BUTTON_SPEC } from '../core/specs/hold-button';
import { defineElement } from '../primitives/define-element';

const DEFAULT_HOLD_MS = 1500;

export function defineHoldButton() {
  defineElement(HOLD_BUTTON_SPEC, ({ props, place, emit }) => (
    <HoldButton
      duration={props.duration ?? DEFAULT_HOLD_MS}
      onConfirm={() => emit('hold')}
      variant={props.variant}
      size={props.size}
      finish={props.finish}
      disabled={props.disabled}
      tooltip={props.tooltip}
      aria-label={props.label}
      type="button"
    >
      {place()}
    </HoldButton>
  ));
}

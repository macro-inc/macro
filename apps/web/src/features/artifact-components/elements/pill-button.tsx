import { PillButton } from '@ui/components/PillButton';
import { PILL_BUTTON_SPEC } from '../core/specs/pill-button';
import { defineElement } from '../primitives/define-element';

export function definePillButton() {
  defineElement(PILL_BUTTON_SPEC, ({ props, slot, place }) => {
    const icon = slot('icon');
    // PillButton draws its icon as a component given a size class.
    const Icon = (iconProps: { class?: string }) => (
      <span class={`inline-flex ${iconProps.class ?? ''}`}>
        {place('icon')}
      </span>
    );
    return (
      <PillButton
        tone={props.tone}
        icon={icon().length > 0 ? Icon : undefined}
        disabled={props.disabled}
        tooltip={props.tooltip}
        aria-label={props.label}
        type={props.type ?? 'button'}
      >
        {place()}
      </PillButton>
    );
  });
}

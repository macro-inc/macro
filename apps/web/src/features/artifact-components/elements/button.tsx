import { Badge } from '@ui/components/Badge';
import { Button } from '@ui/components/Button';
import { BADGE_SPEC } from '../core/specs/badge';
import { BUTTON_SPEC } from '../core/specs/button';
import { defineElement } from '../primitives/define-element';

export function defineButton() {
  defineElement(BUTTON_SPEC, ({ props, place }) => (
    <Button
      variant={props.variant}
      size={props.size}
      finish={props.finish}
      disabled={props.disabled}
      loading={props.loading}
      fullWidth={props.fullWidth}
      tooltip={props.tooltip}
      aria-label={props.label}
      type={props.type ?? 'button'}
    >
      {place()}
    </Button>
  ));
}

export function defineBadge() {
  defineElement(BADGE_SPEC, ({ props, place }) => (
    <Badge variant={props.variant} size={props.size}>
      {place()}
    </Badge>
  ));
}

import { HoverCard } from '@ui/components/HoverCard';
import { HOVER_CARD_SPEC } from '../core/specs/hover-card';
import { defineElement } from '../primitives/define-element';

export function defineHoverCard() {
  defineElement(HOVER_CARD_SPEC, ({ props, place }) => (
    <HoverCard
      as="span"
      placement={props.placement}
      disabled={props.disabled}
      chokeGroup={false}
      content={place('content')}
    >
      {place()}
    </HoverCard>
  ));
}

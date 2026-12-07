import { Scroll } from '@ui/components/Scroll';
import { SCROLL_SPEC } from '../core/specs/scroll';
import { defineElement } from '../primitives/define-element';

export function defineScroll() {
  defineElement(SCROLL_SPEC, ({ props, place }) => (
    <Scroll
      orientation={props.orientation}
      scrollbars={props.scrollbars}
      autoHide={props.alwaysShow ? false : undefined}
    >
      {place()}
    </Scroll>
  ));
}

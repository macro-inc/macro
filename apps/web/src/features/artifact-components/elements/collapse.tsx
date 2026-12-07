import { CollapseTransition } from '@ui/components/CollapseTransition';
import { createSignal, untrack } from 'solid-js';
import { COLLAPSE_SPEC } from '../core/specs/collapse';
import { defineElement } from '../primitives/define-element';

export function defineCollapse() {
  defineElement(COLLAPSE_SPEC, ({ props, place }) => {
    // The page's nodes stay in the body until the closing animation ends,
    // then go back to the element, where the page still finds them. `open`
    // is read untracked: tracking it would rerun the render on every toggle.
    const [present, setPresent] = createSignal(untrack(() => props.open));
    const body = <div>{present() ? place() : null}</div>;
    return (
      <CollapseTransition
        open={props.open}
        axis={props.axis}
        onPresenceChange={setPresent}
      >
        {body}
      </CollapseTransition>
    );
  });
}

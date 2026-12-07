import { Toolbar } from '@ui/components/Toolbar';
import { For } from 'solid-js';
import { TOOLBAR_SPEC } from '../core/specs/toolbar';
import { defineElement } from '../primitives/define-element';

export function defineToolbar() {
  defineElement(TOOLBAR_SPEC, ({ props, slot }) => {
    const children = slot();
    // Each child in place, so an `<hr>` among them becomes a divider where it
    // stands. The toolbar is always rendered, so no child needs parking.
    return (
      <Toolbar orientation={props.orientation} aria-label={props.label}>
        <For each={children()}>
          {(node) =>
            node instanceof HTMLHRElement ? <Toolbar.Divider /> : node
          }
        </For>
      </Toolbar>
    );
  });
}

import { Tooltip } from '@ui/components/Tooltip';
import { TOOLTIP_SPEC } from '../core/specs/tooltip';
import { defineElement } from '../primitives/define-element';

export function defineTooltip() {
  defineElement(TOOLTIP_SPEC, ({ props, slot, place }) => (
    <Tooltip
      label={props.content ?? ''}
      placement={props.placement}
      shortcut={props.shortcut}
      disabled={props.disabled || !props.content}
      as="span"
      tabIndex={focusableChildren(slot()()) ? undefined : 0}
    >
      {place()}
    </Tooltip>
  ));
}

const FOCUSABLE =
  'a[href], button, input, select, textarea, [tabindex], macro-button, macro-select, macro-menu';

/** Whether a keyboard can already reach something in the trigger. */
function focusableChildren(nodes: Node[]) {
  return nodes.some(
    (node) =>
      node instanceof Element &&
      (node.matches(FOCUSABLE) || node.querySelector(FOCUSABLE) !== null)
  );
}

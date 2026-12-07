import { Spinner } from '@ui/components/Spinner';
import { SPINNER_SPEC } from '../core/specs/spinner';
import { defineElement } from '../primitives/define-element';

export function defineSpinner() {
  defineElement(SPINNER_SPEC, ({ props }) => (
    <Spinner
      size={props.size}
      label={props.label}
      decorative={props.decorative}
    />
  ));
}

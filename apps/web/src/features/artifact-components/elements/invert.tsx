import { InvertUtil } from '@ui/components/InvertUtil';
import { INVERT_SPEC } from '../core/specs/invert';
import { defineElement } from '../primitives/define-element';

export function defineInvert() {
  defineElement(INVERT_SPEC, ({ place }) => <InvertUtil>{place()}</InvertUtil>);
}

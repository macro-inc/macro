import { elementSpec } from '../element-spec';
import {
  INPUT_SIZES,
  INPUT_VARIANTS,
  TEXT_FIELD_EVENTS,
  TEXT_FIELD_PROPERTIES,
  TEXT_INPUT_TYPES,
} from './input';

export const INPUT_GROUP_SPEC = elementSpec({
  tag: 'macro-input-group',
  component: 'InputGroup',
  summary:
    'A one-line text field in one frame with things at its edges: an icon or prefix text before it, a unit, a button or a clear button after it.',
  formAssociated: true,
  properties: {
    ...TEXT_FIELD_PROPERTIES,
    clearable: {
      kind: 'boolean',
      description:
        'Shows a clear (×) button at the end while there is text. Clearing sends `input`, and `change` once the field loses focus, as typing does.',
    },
    type: {
      kind: 'string',
      values: TEXT_INPUT_TYPES,
      description: 'What it holds, as on `<input>`. Default `text`.',
    },
    size: {
      kind: 'string',
      values: INPUT_SIZES,
      description:
        'Height: `xs` 20px … `xl` 48px, `field` 36px. Default `md` (32px).',
    },
    variant: {
      kind: 'string',
      values: INPUT_VARIANTS,
      description:
        '`outline` (default) is a bordered field; `value` a borderless filled one.',
    },
    label: {
      kind: 'string',
      description: 'Accessible name, since nothing visible names it.',
    },
  },
  slots: {
    start:
      'Before the text: an icon (`<svg>`) or short text such as `https://`.',
    end: 'After the text: a unit, or a `<macro-button variant="ghost" size="sm">`.',
  },
  events: TEXT_FIELD_EVENTS,
  example:
    '<macro-input-group name="site" label="Website" placeholder="macro.com" clearable>\n  <span slot="start">https://</span>\n</macro-input-group>',
});

import { elementSpec } from '../element-spec';

export const RADIO_GROUP_SPEC = elementSpec({
  tag: 'macro-radio-group',
  component: 'RadioGroup',
  summary:
    'One choice among a few values, all shown at once, with arrow-key movement between them. Options are plain `<option>` children.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'string',
      description:
        "The chosen option's `value`. The attribute is the starting choice (a form reset goes back to it); the property follows the person.",
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    required: {
      kind: 'boolean',
      description:
        'A `<form>` will not submit until one is chosen (needs `name`).',
    },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits the chosen `value`.',
    },
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg'],
      description: 'Radio size: 14, 16 (default `md`) or 20px.',
    },
    variant: {
      kind: 'string',
      values: ['list', 'cards'],
      description:
        '`list` (default) is radios with labels; `cards` frames each option as a card clickable as a whole.',
    },
    orientation: {
      kind: 'string',
      values: ['vertical', 'horizontal'],
      description: 'Stacked (default `vertical`) or in a row.',
    },
    label: {
      kind: 'string',
      description:
        'Accessible name of the group; put a visible heading beside it.',
    },
  },
  slots: {
    '': '`<option value="…">Label</option>` elements; `disabled` options show but cannot be chosen. Change them at any time.',
  },
  events: { change: 'The person chose an option; `value` holds it.' },
  example:
    '<macro-radio-group name="plan" value="team" label="Plan">\n  <option value="solo">Solo</option>\n  <option value="team">Team</option>\n</macro-radio-group>',
});

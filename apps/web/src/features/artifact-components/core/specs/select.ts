import { elementSpec } from '../element-spec';

export const SELECT_SPEC = elementSpec({
  tag: 'macro-select',
  component: 'Select',
  summary:
    'Picks one value from a short list (about a dozen at most) in a styled popup. Options are plain `<option>` children.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'string',
      reflect: true,
      description:
        "The chosen option's `value`. Changes as the person picks one.",
    },
    placeholder: {
      kind: 'string',
      description: 'Shown while nothing is chosen.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value`.',
    },
    label: {
      kind: 'string',
      description: 'Accessible name when no visible label names it.',
    },
  },
  slots: {
    '': '`<option value="…">Label</option>` elements; `disabled` options show but cannot be picked. Change them at any time.',
  },
  events: { change: 'The person picked an option; `value` holds it.' },
  example:
    '<macro-select value="week" label="Range">\n  <option value="day">Day</option>\n  <option value="week">Week</option>\n</macro-select>',
});

import { elementSpec } from '../element-spec';

export const CHECKBOX_SPEC = elementSpec({
  tag: 'macro-checkbox',
  component: 'Checkbox',
  summary:
    'A checkbox for a choice saved with the rest of a form. Use `<macro-switch>` for a setting that applies at once.',
  formAssociated: true,
  properties: {
    checked: {
      kind: 'boolean',
      description:
        'Checked. The attribute is the starting state (a form reset goes back to it); the property follows the person.',
    },
    indeterminate: {
      kind: 'boolean',
      description:
        'Shows a dash for "some": a select-all box over a partly checked list. Checking it clears this.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    required: {
      kind: 'boolean',
      description: 'A `<form>` will not submit until it is checked.',
    },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value` while checked.',
    },
    value: {
      kind: 'string',
      description: 'What it submits while checked. Default `on`.',
    },
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg'],
      description: 'Box size: 14, 16 (default `md`) or 20px.',
    },
    label: {
      kind: 'string',
      description: 'Accessible name when it has no label text.',
    },
  },
  slots: { '': 'The label text; clicking it toggles the box.' },
  events: { change: 'The person toggled it; `checked` holds the new state.' },
  example:
    '<macro-checkbox name="terms" required>I accept the terms</macro-checkbox>',
});

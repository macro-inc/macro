import { elementSpec } from '../element-spec';

export const SWITCH_SPEC = elementSpec({
  tag: 'macro-switch',
  component: 'ToggleSwitch',
  summary:
    'An on/off setting that applies at once. Use `<macro-checkbox>` in a form with a Save button.',
  formAssociated: true,
  properties: {
    checked: {
      kind: 'boolean',
      reflect: true,
      description: 'On. Changes as the person toggles it.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    size: {
      kind: 'string',
      values: ['xs', 'sm', 'md', 'lg'],
      description: '`md` in settings, `sm` (default) in toolbars.',
    },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value` while on.',
    },
    value: {
      kind: 'string',
      description: 'What it submits while on. Default `on`.',
    },
  },
  slots: { '': 'The label, named for the on state.' },
  events: { change: 'Toggled; `checked` holds the new state.' },
  example: '<macro-switch checked>Read receipts</macro-switch>',
});

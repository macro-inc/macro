import { elementSpec } from '../element-spec';

export const DATE_PICKER_SPEC = elementSpec({
  tag: 'macro-date-picker',
  component: 'DatePicker',
  summary:
    'A date field that opens a small calendar with Today and Clear. Holds one day as `YYYY-MM-DD`; no times or ranges (use two pickers for a range).',
  formAssociated: true,
  properties: {
    value: {
      kind: 'string',
      reflect: true,
      description:
        'The picked day as `YYYY-MM-DD`; empty when none. Changes as the person picks or clears one.',
    },
    min: {
      kind: 'string',
      description: 'Earliest day that can be picked, `YYYY-MM-DD` (inclusive).',
    },
    max: {
      kind: 'string',
      description: 'Latest day that can be picked, `YYYY-MM-DD` (inclusive).',
    },
    placeholder: {
      kind: 'string',
      description: 'Shown while no day is picked. Default `Select date`.',
    },
    required: {
      kind: 'boolean',
      description:
        'A day must be picked before the form submits (the calendar opens if not), and Clear is hidden.',
    },
    size: {
      kind: 'string',
      values: ['xs', 'sm', 'md', 'lg', 'xl', 'field'],
      description:
        'Height, matching buttons of the same size. Default `md` (32px); `field` (36px) in forms with labelled fields.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    name: {
      kind: 'string',
      description:
        'Field name in a `<form>`; submits `value` (`YYYY-MM-DD`, or empty).',
    },
    label: {
      kind: 'string',
      description:
        'Accessible name, e.g. `Due date`. Default `Choose date`. Set it when no visible label names the field.',
    },
  },
  events: {
    change:
      'The person picked or cleared a day; `value` holds it (`YYYY-MM-DD`, or empty).',
  },
  example:
    '<macro-date-picker name="due" label="Due date" value="2026-11-12"></macro-date-picker>',
});

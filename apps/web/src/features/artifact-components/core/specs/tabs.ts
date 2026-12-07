import { elementSpec } from '../element-spec';

export const TABS_SPEC = elementSpec({
  tag: 'macro-tabs',
  component: 'Tabs',
  summary:
    'A row of pill tabs choosing one of a few values (2 to 6), all visible at once: switch a view, a period, a filter. It shows no panels itself; listen for `change`. Use `<macro-tab-selector>` for tabs that each show a panel of content.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'string',
      reflect: true,
      description:
        "The chosen option's `value`. Changes as the person picks one.",
    },
    variant: {
      kind: 'string',
      values: ['grouped', 'pills', 'choices', 'choices-filled'],
      description:
        '`grouped` (default): pills in one rounded frame, for view tabs. `pills`: separate pills. `choices`: small preset chips for a form value; `choices-filled`: the same, filled.',
    },
    size: {
      kind: 'string',
      values: ['xs', 'sm', 'md', 'lg', 'xl'],
      description:
        'Height, matching buttons of the same size. Default `md` (32px); `sm` (28px) in compact headers.',
    },
    fullWidth: {
      kind: 'boolean',
      description: 'Stretch to the container, options sharing it equally.',
    },
    wrap: {
      kind: 'boolean',
      description: 'Let many options flow onto more lines (as separate pills).',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value`.',
    },
    label: {
      kind: 'string',
      description:
        'Accessible name of the group, e.g. `Period`. Default `Tabs`.',
    },
  },
  slots: {
    '': '`<option value="…">Label</option>` elements; `disabled` options show but cannot be picked. Change them at any time.',
  },
  events: { change: 'The person picked an option; `value` holds it.' },
  example:
    '<macro-tabs value="week" label="Period">\n  <option value="day">Day</option>\n  <option value="week">Week</option>\n  <option value="month">Month</option>\n</macro-tabs>',
});

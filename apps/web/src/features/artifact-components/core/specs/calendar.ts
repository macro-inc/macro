import { elementSpec } from '../element-spec';

export const CALENDAR_SPEC = elementSpec({
  tag: 'macro-calendar',
  component: 'Calendar',
  summary:
    'An always-visible month calendar that picks one day. Use `<macro-date-picker>` for a compact field that opens one.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'string',
      reflect: true,
      description:
        'The picked day as `YYYY-MM-DD`. Changes as the person picks one. The calendar opens on its month, or on today’s when empty.',
    },
    min: {
      kind: 'string',
      description: 'Earliest day that can be picked, `YYYY-MM-DD` (inclusive).',
    },
    max: {
      kind: 'string',
      description: 'Latest day that can be picked, `YYYY-MM-DD` (inclusive).',
    },
    markers: {
      kind: 'json',
      description:
        'Coloured dots under days: an object from `YYYY-MM-DD` to an array of CSS colors (up to 4 dots shown), e.g. `{"2026-11-03":["#2563eb"]}`. Decorative only.',
    },
    disabled: {
      kind: 'boolean',
      description: 'No day can be picked; the months can still be browsed.',
    },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value` (`YYYY-MM-DD`).',
    },
  },
  events: {
    change: 'The person picked a day; `value` holds it as `YYYY-MM-DD`.',
  },
  example:
    '<macro-calendar name="day" value="2026-11-12" min="2026-11-01"></macro-calendar>',
});

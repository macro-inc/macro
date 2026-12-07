import { elementSpec } from '../element-spec';

export const PILL_BUTTON_SPEC = elementSpec({
  tag: 'macro-pill-button',
  component: 'PillButton',
  summary:
    'A compact rounded call to action for empty states and setup cards, with an optional leading icon.',
  properties: {
    tone: {
      kind: 'string',
      values: ['cta', 'subtle'],
      description:
        '`cta` (default) is solid with strong ink; `subtle` is the quieter secondary look.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    tooltip: { kind: 'string', description: 'Text shown on hover and focus.' },
    label: { kind: 'string', description: 'Accessible name.' },
    type: {
      kind: 'string',
      values: ['button', 'reset'],
      description:
        '`reset` resets the `<form>` it is in. Default `button`. Artifact pages cannot submit forms: handle `click` and read the form with `new FormData(form)`.',
    },
  },
  slots: {
    '': 'The label.',
    icon: 'A leading icon, e.g. an inline `<svg>` 16px square.',
  },
  events: { click: 'A person pressed it (never while disabled).' },
  example: '<macro-pill-button>Create a project</macro-pill-button>',
});

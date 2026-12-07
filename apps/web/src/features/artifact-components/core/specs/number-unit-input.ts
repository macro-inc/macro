import { elementSpec } from '../element-spec';

export const NUMBER_UNIT_INPUT_SPEC = elementSpec({
  tag: 'macro-number-unit-input',
  component: 'NumberUnitInput',
  summary:
    'A short number field with its unit beside it (`30 min`), optionally with − and + buttons. Arrow keys step it; leaving it clamps to `min`/`max`.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'number',
      description:
        'The number, unset while empty. The attribute is the starting value (a form reset goes back to it); the property follows the person.',
    },
    unit: {
      kind: 'string',
      description: 'The unit shown after the number, e.g. `min` or `%`.',
    },
    min: { kind: 'number', description: 'The lowest value.' },
    max: { kind: 'number', description: 'The highest value.' },
    step: {
      kind: 'number',
      description: 'How far the arrow keys and buttons move it. Default 1.',
    },
    controls: {
      kind: 'boolean',
      description: 'Shows − and + buttons on either side.',
    },
    placeholder: { kind: 'string', description: 'Shown while it is empty.' },
    disabled: { kind: 'boolean', description: 'Not available.' },
    readonly: {
      kind: 'boolean',
      description: 'Shown and selectable, but not editable.',
    },
    required: {
      kind: 'boolean',
      description: 'A `<form>` will not submit while it is empty.',
    },
    name: {
      kind: 'string',
      description:
        'Field name in a `<form>`; submits `value` (empty when unset).',
    },
    label: {
      kind: 'string',
      description:
        'Accessible name (the unit is not one), since nothing visible names it.',
    },
  },
  events: {
    input: 'Each keystroke; `value` already holds the number typed so far.',
    change:
      'The value settled: Enter or leaving the field after typing, an arrow key, or a − / + press.',
  },
  example:
    '<macro-number-unit-input name="duration" label="Duration" unit="min" value="30" min="0" max="120" step="5" controls></macro-number-unit-input>',
});

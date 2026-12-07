import { elementSpec } from '../element-spec';

export const SLIDER_SPEC = elementSpec({
  tag: 'macro-slider',
  component: 'Slider',
  summary:
    'Picks a number in a range by dragging a thumb or with the arrow keys. Pair it with a `<macro-number-unit-input>` when exact values matter.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'number',
      description:
        'The number. The attribute is the starting value (a form reset goes back to it); the property follows the thumb. Default `min`.',
    },
    min: { kind: 'number', description: 'The low end. Default 0.' },
    max: { kind: 'number', description: 'The high end. Default 100.' },
    step: {
      kind: 'number',
      description: 'The value moves in these steps. Default 1.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value`.',
    },
    label: {
      kind: 'string',
      description:
        'The visible label above the track, and the only accessible name the slider gets.',
    },
    showValue: {
      kind: 'boolean',
      description: 'Shows the current value at the end of the label row.',
    },
  },
  events: {
    input:
      'The value moved (while dragging, or per arrow key); `value` holds it.',
    change:
      'The person let go of the thumb, or moved it by key and then left it; `value` holds where it settled.',
  },
  example:
    '<macro-slider name="volume" label="Volume" value="40" show-value></macro-slider>',
});

import { elementSpec } from '../element-spec';

export const COLOR_PICKER_SPEC = elementSpec({
  tag: 'macro-color-picker',
  component: 'ColorPicker',
  summary:
    'An inline color picker: a saturation/brightness field, a hue slider, an optional opacity slider, a swatch, and a hex text field.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'string',
      reflect: true,
      description:
        'The color as hex: `#rrggbb`, or `#rrggbbaa` when not fully opaque. Accepts any hex color when set. Updates live while the person drags. Default `#000000`.',
    },
    alpha: {
      kind: 'boolean',
      description: 'Show the opacity slider. Off by default.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    readonly: {
      kind: 'boolean',
      description: 'Shows the color without letting the person change it.',
    },
    name: {
      kind: 'string',
      description: 'Field name in a `<form>`; submits `value`.',
    },
  },
  events: {
    change:
      'The person finished a change (a drag or key press ended, or a hex value was entered); `value` holds the color.',
  },
  example:
    '<macro-color-picker name="accent" value="#2563eb"></macro-color-picker>',
});

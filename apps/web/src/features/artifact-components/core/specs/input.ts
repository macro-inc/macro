import { elementSpec } from '../element-spec';

/** `InputSize`: the Button heights that also fit a field. */
export const INPUT_SIZES = ['xs', 'sm', 'md', 'lg', 'xl', 'field'] as const;

/** `InputVariant`, without `bare`, which only a frame that draws its own
 * edge may use. */
export const INPUT_VARIANTS = ['outline', 'value'] as const;

export const TEXT_INPUT_TYPES = [
  'text',
  'email',
  'url',
  'tel',
  'search',
  'password',
] as const;

/** What every single-line text field takes. */
export const TEXT_FIELD_PROPERTIES = {
  value: {
    kind: 'string',
    description:
      'The text. The attribute is the starting text (a form reset goes back to it); the property follows what the person types.',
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
    description: 'Field name in a `<form>`; submits `value`.',
  },
  autocomplete: {
    kind: 'string',
    description:
      'The browser autofill hint, as on `<input>` (`email`, `name`, `off`…).',
  },
} as const;

/** The events of every text field. */
export const TEXT_FIELD_EVENTS = {
  input: 'Each edit; `value` already holds the new text.',
  change:
    'The person committed an edit (Enter, or leaving the field after changing it).',
} as const;

export const INPUT_SPEC = elementSpec({
  tag: 'macro-input',
  component: 'Input',
  summary:
    'A one-line text field with no visible label. Use `<macro-text-field>` when it needs a label, a hint or an error.',
  formAssociated: true,
  properties: {
    ...TEXT_FIELD_PROPERTIES,
    type: {
      kind: 'string',
      values: TEXT_INPUT_TYPES,
      description: 'What it holds, as on `<input>`. Default `text`.',
    },
    size: {
      kind: 'string',
      values: INPUT_SIZES,
      description:
        'Height, matching `<macro-button>` sizes: `xs` 20px … `xl` 48px, `field` 36px for forms. Default `md` (32px).',
    },
    variant: {
      kind: 'string',
      values: INPUT_VARIANTS,
      description:
        '`outline` (default) is a bordered field; `value` a borderless filled one, for values edited in place.',
    },
    label: {
      kind: 'string',
      description: 'Accessible name, since nothing visible names it.',
    },
  },
  events: TEXT_FIELD_EVENTS,
  example:
    '<macro-input name="q" type="search" placeholder="Search" label="Search"></macro-input>',
});

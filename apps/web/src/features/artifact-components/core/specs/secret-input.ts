import { elementSpec } from '../element-spec';
import { INPUT_SIZES, TEXT_FIELD_EVENTS } from './input';

/** What a field for a secret takes; a stored secret is never its value. */
export const SECRET_PROPERTIES = {
  value: {
    kind: 'string',
    description:
      'What the person has typed so far. Never put a stored secret here.',
  },
  saved: {
    kind: 'boolean',
    description:
      'A secret is already stored: the empty field shows a mask (••••) in place of the placeholder.',
  },
  disabled: { kind: 'boolean', description: 'Not available.' },
  required: {
    kind: 'boolean',
    description: 'A `<form>` will not submit while it is empty.',
  },
  name: {
    kind: 'string',
    description: 'Field name in a `<form>`; submits what was typed.',
  },
  size: {
    kind: 'string',
    values: INPUT_SIZES,
    description:
      'Height: `xs` 20px … `xl` 48px, `field` 36px. Default `md` (32px).',
  },
  label: {
    kind: 'string',
    description: 'Accessible name, since nothing visible names it.',
  },
} as const;

export const SECRET_INPUT_SPEC = elementSpec({
  tag: 'macro-secret-input',
  component: 'SecretInput',
  summary:
    'A masked field for a password, token or other secret. An eye button reveals what is being typed; spellcheck and autocorrect stay off.',
  formAssociated: true,
  properties: {
    ...SECRET_PROPERTIES,
    placeholder: { kind: 'string', description: 'Shown while it is empty.' },
    autocomplete: {
      kind: 'string',
      values: ['new-password', 'current-password', 'off'],
      description:
        "How the browser's password manager treats it: `new-password` (default) when setting a secret, `current-password` when signing in, `off` for secrets it should not fill.",
    },
  },
  events: TEXT_FIELD_EVENTS,
  example:
    '<macro-secret-input name="token" label="Access token" placeholder="Paste a token"></macro-secret-input>',
});

import { elementSpec } from '../element-spec';
import {
  INPUT_SIZES,
  TEXT_FIELD_EVENTS,
  TEXT_FIELD_PROPERTIES,
  TEXT_INPUT_TYPES,
} from './input';

export const TEXT_FIELD_SPEC = elementSpec({
  tag: 'macro-text-field',
  component: 'TextField',
  summary:
    'A labelled text field for forms: a visible label, the field, and a hint or an error under it. `multiline` makes it a growing text area.',
  formAssociated: true,
  properties: {
    ...TEXT_FIELD_PROPERTIES,
    label: {
      kind: 'string',
      description: 'The visible label above the field; also its name.',
    },
    description: {
      kind: 'string',
      description: 'A hint under the field, read with it.',
    },
    error: {
      kind: 'string',
      description:
        'An error under the field. While set, the field shows as invalid; clear it to remove.',
    },
    multiline: {
      kind: 'boolean',
      description:
        'A text area that grows with its text instead of a one-line field. Enter adds a line.',
    },
    type: {
      kind: 'string',
      values: TEXT_INPUT_TYPES,
      description:
        'What a one-line field holds, as on `<input>`. Default `text`.',
    },
    size: {
      kind: 'string',
      values: INPUT_SIZES,
      description:
        'Height of a one-line field: `xs` 20px … `xl` 48px, `field` 36px. Default `md` (32px).',
    },
  },
  events: TEXT_FIELD_EVENTS,
  example:
    '<macro-text-field name="project" label="Project name" description="Shown to everyone on the team."></macro-text-field>',
});

import { elementSpec } from '../element-spec';
import { TEXT_FIELD_EVENTS } from './input';
import { SECRET_PROPERTIES } from './secret-input';

export const API_KEY_INPUT_SPEC = elementSpec({
  tag: 'macro-api-key-input',
  component: 'ApiKeyInput',
  summary:
    'A `<macro-secret-input>` for pasting an API key: a key icon, and the provider’s key prefix in the placeholder.',
  formAssociated: true,
  properties: {
    ...SECRET_PROPERTIES,
    keyPrefix: {
      kind: 'string',
      description:
        'The key’s public prefix, such as `sk-ant-`: the placeholder reads `sk-ant-…`, or `sk-ant-••••` once `saved`.',
    },
  },
  events: TEXT_FIELD_EVENTS,
  example:
    '<macro-api-key-input name="key" label="API key" key-prefix="sk-"></macro-api-key-input>',
});

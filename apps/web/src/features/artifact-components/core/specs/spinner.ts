import { elementSpec } from '../element-spec';

export const SPINNER_SPEC = elementSpec({
  tag: 'macro-spinner',
  component: 'Spinner',
  summary:
    'An indeterminate loading ring in the current text color. Use `macro-progress-ring` when progress can be measured.',
  properties: {
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg'],
      description: '`sm` 16px, `md` 20px (default), `lg` 32px.',
    },
    label: {
      kind: 'string',
      description:
        'What is loading, read to screen readers. Default "Loading…".',
    },
    decorative: {
      kind: 'boolean',
      description:
        'Hidden from screen readers, for a spinner beside text that already says it is loading.',
    },
  },
  example: '<macro-spinner label="Loading results"></macro-spinner>',
});

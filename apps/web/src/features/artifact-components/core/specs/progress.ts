import { elementSpec } from '../element-spec';

export const PROGRESS_PILL_SPEC = elementSpec({
  tag: 'macro-progress-pill',
  component: 'ProgressPill',
  summary:
    'A small label with a ring filling clockwise for completed out of total, e.g. "2 of 4 done". Not a button.',
  properties: {
    value: { kind: 'number', description: 'How many are done. Default 0.' },
    max: { kind: 'number', description: 'How many in total. Default 0.' },
    label: {
      kind: 'string',
      description: 'The text shown, which also names it, e.g. "2 of 4 done".',
    },
    size: {
      kind: 'string',
      values: ['xs', 'sm', 'md', 'lg'],
      description: 'Default `xs`.',
    },
  },
  example:
    '<macro-progress-pill value="2" max="4" label="2 of 4 done"></macro-progress-pill>',
});

export const PROGRESS_RING_SPEC = elementSpec({
  tag: 'macro-progress-ring',
  component: 'ProgressRing',
  summary:
    'A ring in the accent color filling clockwise; without `value` it spins, for progress that cannot be measured.',
  properties: {
    value: {
      kind: 'number',
      description:
        'The completed fraction, 0 to 1. Unset: indeterminate, a spinning arc.',
    },
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg'],
      description: '`sm` 12px, `md` 16px (default), `lg` 44px.',
    },
    label: {
      kind: 'string',
      description:
        'What is progressing, read to screen readers with the percentage. Without it the ring is decorative.',
    },
  },
  example:
    '<macro-progress-ring value="0.6" size="lg" label="Upload"></macro-progress-ring>',
});

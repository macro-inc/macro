import { elementSpec } from '../element-spec';

export const BADGE_SPEC = elementSpec({
  tag: 'macro-badge',
  component: 'Badge',
  summary: 'A short status or count label.',
  properties: {
    variant: {
      kind: 'string',
      values: ['ghost', 'secondary', 'outline', 'accent', 'violet', 'success'],
      description: 'Its color. Default `ghost`.',
    },
    size: {
      kind: 'string',
      values: ['xs', 'sm', 'md', 'lg'],
      description: 'Default `md`.',
    },
  },
  slots: { '': 'The label.' },
  example: '<macro-badge variant="success">Live</macro-badge>',
});

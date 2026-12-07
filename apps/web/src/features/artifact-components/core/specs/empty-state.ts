import { elementSpec } from '../element-spec';

export const EMPTY_STATE_SPEC = elementSpec({
  tag: 'macro-empty-state',
  component: 'EmptyStatePanel',
  summary:
    'What a view shows when it has nothing yet: a heading, a description and actions, placed a little above the middle of the space you give it. Announced to screen readers.',
  properties: {
    heading: { kind: 'string', description: 'The headline.' },
    description: { kind: 'string', description: 'A sentence under it.' },
    centered: {
      kind: 'boolean',
      description:
        'Centers the text, for simple states like "No results". Default is left-aligned.',
    },
  },
  slots: {
    actions: 'Buttons under the description, e.g. `<macro-button>`s.',
    '': 'More content under the actions.',
  },
  example:
    '<macro-empty-state centered heading="No results" description="Try a different search." style="display:block;height:300px"></macro-empty-state>',
});

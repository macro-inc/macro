import { elementSpec } from '../element-spec';

export const NOTIFICATION_STACK_SPEC = elementSpec({
  tag: 'macro-notification-stack',
  component: 'NotificationStack',
  summary:
    'A short queue of independent updates resting as a stack of cards, the newest in front; Show all (or a click on the stack) spreads them into a list. Each child element is one card. Renders nothing with no cards.',
  properties: {
    label: {
      kind: 'string',
      description: 'Accessible name of the stack. Default `Notifications`.',
    },
    expanded: {
      kind: 'boolean',
      reflect: true,
      description:
        'Spread into a list. Set it to expand; it changes as the person toggles. A stack of fewer than two cards is never expanded.',
    },
  },
  slots: {
    '': 'One element per card, e.g. a `<div>` with padding. The last card is in front, and a card appended later goes to the front. Remove a card with `card.remove()`; it animates out.',
    heading:
      'The header above the stack, e.g. `<span slot="heading">3 updates</span>`.',
  },
  events: {
    expandedchange:
      'The person expanded or collapsed it; `expanded` holds which.',
  },
  example:
    '<macro-notification-stack label="Updates">\n  <strong slot="heading">2 updates</strong>\n  <div style="padding:12px">Build passed.</div>\n  <div style="padding:12px">Review requested.</div>\n</macro-notification-stack>',
});

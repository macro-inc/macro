import { elementSpec } from '../element-spec';

export const HOVER_CARD_PLACEMENTS = [
  'top',
  'top-start',
  'top-end',
  'bottom',
  'bottom-start',
  'bottom-end',
  'left',
  'left-start',
  'left-end',
  'right',
  'right-start',
  'right-end',
] as const;

export const HOVER_CARD_SPEC = elementSpec({
  tag: 'macro-hover-card',
  component: 'HoverCard',
  summary:
    'A rich preview card that opens while the pointer rests on its children, and may hold links and buttons. Pointer only: it never opens from the keyboard or on touch devices, so never put essential information only here. Use `macro-tooltip` for short text.',
  properties: {
    placement: {
      kind: 'string',
      values: HOVER_CARD_PLACEMENTS,
      description: 'Where the card opens. Default `bottom`.',
    },
    disabled: { kind: 'boolean', description: 'Never opens.' },
  },
  slots: {
    '': 'What the card describes (the hover target).',
    content: "The card's content: any HTML, links and buttons included.",
  },
  example:
    '<macro-hover-card>\n  <a href="#ada">Ada Lovelace</a>\n  <div slot="content">Analyst · London<br><macro-button size="sm">Message</macro-button></div>\n</macro-hover-card>',
});

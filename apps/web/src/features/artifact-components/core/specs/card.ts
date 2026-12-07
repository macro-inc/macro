import { elementSpec } from '../element-spec';

export const CARD_SPEC = elementSpec({
  tag: 'macro-card',
  component: 'Card',
  summary:
    'A rounded frame for one piece of content: optional media, a heading and description, a body, and a footer. Its height follows its content.',
  properties: {
    variant: {
      kind: 'string',
      values: ['ghost', 'outlined', 'filled', 'raised'],
      description:
        '`outlined` (default) a muted edge, `filled` the surface color with an edge, `raised` an elevated surface for a card standing on the page, `ghost` no frame.',
    },
    heading: { kind: 'string', description: 'The title.' },
    description: {
      kind: 'string',
      description: 'A muted line under the title.',
    },
  },
  slots: {
    '': 'The body: any HTML.',
    media: 'An image or chart across the top; give it a height.',
    footer: 'Actions or metadata along the bottom, above a divider.',
  },
  example:
    '<macro-card heading="Q3 revenue" description="Updated hourly">\n  <p>$1.2M, up 8% on Q2.</p>\n  <macro-button slot="footer" variant="secondary">Details</macro-button>\n</macro-card>',
});

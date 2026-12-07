import { elementSpec } from '../element-spec';

export const ITEM_SPEC = elementSpec({
  tag: 'macro-item',
  component: 'Item',
  summary:
    'A content row for lists: a leading icon or picture, a heading with description and metadata, and actions at the end.',
  properties: {
    variant: {
      kind: 'string',
      values: ['ghost', 'outlined', 'filled'],
      description:
        '`ghost` (default) no frame, `outlined` a muted edge, `filled` the surface color with an edge.',
    },
    size: {
      kind: 'string',
      values: ['sm', 'md'],
      description: '`sm` for compact rows (less padding). Default `md`.',
    },
    heading: { kind: 'string', description: 'The bold title line.' },
    description: { kind: 'string', description: 'A muted line under it.' },
  },
  slots: {
    '': 'More content under the description and metadata.',
    icon: 'A small 16px icon aligned with the title.',
    media: 'A 40px tile at the start: an image, avatar or larger icon.',
    metadata: 'Small muted details under the description (dates, counts).',
    actions: 'Controls at the end, e.g. `<macro-button>`s.',
  },
  example:
    '<macro-item variant="outlined" heading="Design review" description="Thursday, 3pm">\n  <macro-avatar slot="media" size="lg" name="Ada Lovelace"></macro-avatar>\n  <macro-button slot="actions" variant="ghost">Join</macro-button>\n</macro-item>',
});

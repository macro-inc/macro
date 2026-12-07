import { elementSpec } from '../element-spec';

export const SCROLL_SPEC = elementSpec({
  tag: 'macro-scroll',
  component: 'Scroll',
  summary:
    'A scrolling area with Macro\'s thin overlay scrollbar, which shows while scrolling or hovering. It fills the height you give it (e.g. `style="display:block;height:300px"`).',
  properties: {
    orientation: {
      kind: 'string',
      values: ['vertical', 'horizontal', 'both'],
      description: 'Which ways it scrolls. Default `vertical`.',
    },
    scrollbars: {
      kind: 'string',
      values: ['vertical', 'horizontal', 'both', 'none'],
      description:
        'Which scrollbars to draw when content overflows. Default `vertical`; set `horizontal` or `both` for sideways scrolling.',
    },
    alwaysShow: {
      kind: 'boolean',
      description: 'Keeps the scrollbar visible instead of hiding it at rest.',
    },
  },
  slots: { '': 'The content.' },
  example:
    '<macro-scroll style="display:block;height:240px">\n  <p>…long content…</p>\n</macro-scroll>',
});

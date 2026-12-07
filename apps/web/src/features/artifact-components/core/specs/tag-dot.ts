import { elementSpec } from '../element-spec';

export const TAG_DOT_SPEC = elementSpec({
  tag: 'macro-tag-dot',
  component: 'TagDot',
  summary:
    'A small color dot for a tag or category, split like a pie when given several colors. Decorative: put a text label beside it.',
  properties: {
    fill: {
      kind: 'string',
      description:
        'Its CSS color, e.g. `var(--color-green)` or `#e11d48`. Default a muted gray.',
    },
    fills: {
      kind: 'json',
      description:
        'Several CSS colors as a JSON array, shown as pie slices (up to four distinct; repeating one makes its slice larger). Overrides `fill`.',
    },
    size: {
      kind: 'string',
      values: ['sm', 'md', 'lg'],
      description: '`sm` 8px, `md` 10px (default), `lg` 12px.',
    },
  },
  example: '<macro-tag-dot fill="var(--color-green)"></macro-tag-dot> Shipped',
});

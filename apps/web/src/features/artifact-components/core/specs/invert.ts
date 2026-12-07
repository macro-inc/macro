import { elementSpec } from '../element-spec';

export const INVERT_SPEC = elementSpec({
  tag: 'macro-invert',
  component: 'InvertUtil',
  summary:
    "Flips the theme's colors for what is inside: dark on a light page, light on a dark one. It paints nothing itself: give its child `background: var(--color-surface); color: var(--color-ink)`. Macro elements inside follow the inverted colors.",
  properties: {},
  slots: { '': 'The inverted section.' },
  example:
    '<macro-invert>\n  <div style="background:var(--color-surface);color:var(--color-ink);padding:16px;border-radius:12px">\n    Tip: press <macro-button size="sm">Share</macro-button> to invite.\n  </div>\n</macro-invert>',
});

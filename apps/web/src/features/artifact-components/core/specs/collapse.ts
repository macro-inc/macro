import { elementSpec } from '../element-spec';

export const COLLAPSE_SPEC = elementSpec({
  tag: 'macro-collapse',
  component: 'CollapseTransition',
  summary:
    'Content that slides open and closed (and fades) when `open` changes. It has no trigger of its own: toggle `open` from a button.',
  properties: {
    open: { kind: 'boolean', description: 'Shown. Default closed.' },
    axis: {
      kind: 'string',
      values: ['height', 'width'],
      description:
        '`height` (default) for a section below a heading, `width` for a side column.',
    },
  },
  slots: {
    '': 'The content. While closed it stays in the page, hidden, so scripts still find it by id.',
  },
  example:
    '<macro-button id="more" variant="ghost">Details</macro-button>\n<macro-collapse id="details"><p>…</p></macro-collapse>\n<script>more.onclick = () => (details.open = !details.open);</script>',
});

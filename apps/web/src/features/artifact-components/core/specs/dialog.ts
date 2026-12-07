import { elementSpec } from '../element-spec';

export const DIALOG_SPEC = elementSpec({
  tag: 'macro-dialog',
  component: 'Dialog',
  summary:
    'A modal dialog (a bottom sheet on phones). It traps focus while open, closes on Escape or a click outside, and returns focus to where it was.',
  properties: {
    open: {
      kind: 'boolean',
      reflect: true,
      description:
        'Shown. Set it to open; it clears when the person closes it.',
    },
    heading: {
      kind: 'string',
      description: 'The title, and its accessible name.',
    },
    position: {
      kind: 'string',
      values: ['center', 'top'],
      description: 'Where it sits on desktop. Default `center`.',
    },
  },
  slots: {
    '': 'The body: any HTML, forms included.',
    footer: 'Actions along the bottom, e.g. `<macro-button>`s.',
  },
  events: { close: 'It closed (Escape, outside click, or `close()`).' },
  methods: { show: 'Opens it.', close: 'Closes it.' },
  example:
    '<macro-dialog heading="Share">\n  <p>Anyone with the link can view.</p>\n  <macro-button slot="footer" variant="accent">Done</macro-button>\n</macro-dialog>',
});

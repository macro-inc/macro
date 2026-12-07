import { elementSpec } from '../element-spec';

export const PANEL_SPEC = elementSpec({
  tag: 'macro-panel',
  component: 'Panel',
  summary:
    'A bordered pane filling the height you give it: a header, a toolbar and a footer, each 40px high and divided off, around a body that takes the rest. Size it (e.g. `style="display:block;height:400px"`).',
  properties: {
    scrollable: {
      kind: 'boolean',
      description:
        "The body scrolls, with Macro's scrollbar, when its content is taller. Without it, overflow is cut off.",
    },
  },
  slots: {
    '': 'The body.',
    header: 'A title row.',
    toolbar: 'Controls under the header.',
    footer: 'A row along the bottom.',
  },
  example:
    '<macro-panel scrollable style="display:block;height:320px">\n  <strong slot="header">Activity</strong>\n  <p>…</p>\n</macro-panel>',
});

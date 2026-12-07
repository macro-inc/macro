import { elementSpec } from '../element-spec';

export const TOOLBAR_SPEC = elementSpec({
  tag: 'macro-toolbar',
  component: 'Toolbar',
  summary:
    'A floating bar of controls on a raised surface. Tab moves between its controls (no arrow-key navigation).',
  properties: {
    orientation: {
      kind: 'string',
      values: ['horizontal', 'vertical'],
      description: 'Default `horizontal`.',
    },
    label: {
      kind: 'string',
      description: 'Accessible name, e.g. "Formatting".',
    },
  },
  slots: {
    '': 'Controls, usually `<macro-button variant="ghost">`; an `<hr>` between them becomes a divider.',
  },
  example:
    '<macro-toolbar label="Formatting">\n  <macro-button variant="ghost" size="sm">Bold</macro-button>\n  <macro-button variant="ghost" size="sm">Italic</macro-button>\n  <hr>\n  <macro-button variant="ghost" size="sm">Link</macro-button>\n</macro-toolbar>',
});

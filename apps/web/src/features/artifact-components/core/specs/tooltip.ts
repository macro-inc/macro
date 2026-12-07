import { elementSpec } from '../element-spec';

export const PLACEMENTS = ['top', 'bottom', 'left', 'right'] as const;

export const TOOLTIP_SPEC = elementSpec({
  tag: 'macro-tooltip',
  component: 'Tooltip',
  summary:
    'Extra context on desktop hover or keyboard focus around its children. Touch devices never show it, so never put essential information only here.',
  properties: {
    content: { kind: 'string', description: 'The tooltip text.' },
    placement: {
      kind: 'string',
      values: PLACEMENTS,
      description: 'Side it opens on. Default `bottom`.',
    },
    shortcut: {
      kind: 'string',
      description: 'A keyboard shortcut shown beside the text, e.g. `Mod+K`.',
    },
    disabled: { kind: 'boolean', description: 'Never shows.' },
  },
  slots: {
    '': 'What it describes. Plain text gets focus so keyboard users reach it.',
  },
  example:
    '<macro-tooltip content="Updated hourly"><span>Revenue</span></macro-tooltip>',
});

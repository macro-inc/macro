import { elementSpec } from '../element-spec';
import { BUTTON_SIZES, BUTTON_VARIANTS } from './button';

export const BUTTON_GROUP_SPEC = elementSpec({
  tag: 'macro-button-group',
  component: 'ButtonGroup',
  summary:
    'Related actions joined in one frame, like a toolbar segment. Its segments are plain `<button>` children, split by `<hr>` dividers; each keeps its own listeners.',
  properties: {
    variant: {
      kind: 'string',
      values: BUTTON_VARIANTS,
      description:
        "The frame's and every segment's variant. Default `secondary`.",
    },
    size: {
      kind: 'string',
      values: BUTTON_SIZES,
      description:
        'Segment size: `xs`–`xl` for labelled segments, `icon-*` for icon-only ones. Default `md`.',
    },
    finish: {
      kind: 'string',
      values: ['flat', 'raised'],
      description: '`raised` adds the elevated edge to the frame.',
    },
    label: {
      kind: 'string',
      description: "The group's accessible name, e.g. `Text formatting`.",
    },
  },
  slots: {
    '': '`<button>` segments and `<hr>` dividers. A segment shows the button\'s content and copies its `disabled`, `aria-label`, `aria-pressed` (shown pressed when `"true"`) and `title` (shown as a tooltip); change them at any time.',
  },
  events: {
    click:
      'Pressing a segment clicks its `<button>`: its own listeners and `onclick` run. Listen on the `<button>`, not the group.',
  },
  example:
    '<macro-button-group label="View">\n  <button id="list" aria-pressed="true">List</button>\n  <button id="board">Board</button>\n  <hr>\n  <button id="refresh">Refresh</button>\n</macro-button-group>',
});

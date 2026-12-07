import { elementSpec } from '../element-spec';

export const SIDE_NAV_SPEC = elementSpec({
  tag: 'macro-side-nav',
  component: 'SideNav',
  summary:
    'A 220px vertical navigation column, like Settings in Macro, holding `<macro-side-nav-group>`s or `<macro-side-nav-item>`s.',
  properties: {},
  slots: { '': 'Groups or items.' },
  example:
    '<macro-side-nav>\n  <macro-side-nav-group label="General">\n    <macro-side-nav-item active>Overview</macro-side-nav-item>\n    <macro-side-nav-item>Members</macro-side-nav-item>\n  </macro-side-nav-group>\n</macro-side-nav>',
});

export const SIDE_NAV_GROUP_SPEC = elementSpec({
  tag: 'macro-side-nav-group',
  component: 'SideNav.Group',
  summary: 'A labelled set of rows in a `<macro-side-nav>`.',
  properties: {
    label: { kind: 'string', description: 'The small heading above the rows.' },
  },
  slots: { '': '`<macro-side-nav-item>`s.' },
  example:
    '<macro-side-nav-group label="General">\n  <macro-side-nav-item>Overview</macro-side-nav-item>\n</macro-side-nav-group>',
});

export const SIDE_NAV_ITEM_SPEC = elementSpec({
  tag: 'macro-side-nav-item',
  component: 'SideNav.Item',
  summary:
    'One row of a `<macro-side-nav>`: a button. It does not mark itself active; set `active` on the chosen row when `choose` fires.',
  properties: {
    active: {
      kind: 'boolean',
      description: 'The current section: highlighted.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
  },
  slots: {
    '': 'The label.',
    icon: 'A 16px icon before the label (e.g. an `<svg>`).',
  },
  events: { choose: 'A person chose the row (click, Enter or Space).' },
  example: '<macro-side-nav-item active>Overview</macro-side-nav-item>',
});

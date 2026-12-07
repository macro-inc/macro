import { elementSpec } from '../element-spec';

export const TAB_SELECTOR_SPEC = elementSpec({
  tag: 'macro-tab-selector',
  component: 'TabSelector',
  summary:
    'Tabs that each show a panel of the page’s own content: a scrollable row of pill tabs above the selected panel. Each child element with `data-tab` is one panel. Use `<macro-tabs>` for a plain value switch without panels.',
  properties: {
    value: {
      kind: 'string',
      reflect: true,
      description:
        "The selected panel's `data-tab`. Changes as the person picks a tab. Default: the first panel.",
    },
    label: {
      kind: 'string',
      description: 'Accessible name of the tab list, e.g. `Report sections`.',
    },
  },
  slots: {
    '': 'Panels: any elements with `data-tab="<value>"` and `data-label="<tab name>"` (the name defaults to the value), e.g. `<section data-tab="summary" data-label="Summary">…</section>`. Only the selected one shows; the others stay in the page, hidden, so ids still resolve. A panel with `data-disabled` has a tab that cannot be picked. Children without `data-tab` are ignored.',
  },
  events: {
    change: 'The person picked a tab; `value` holds its `data-tab`.',
  },
  example:
    '<macro-tab-selector label="Report">\n  <section data-tab="summary" data-label="Summary"><p>Totals…</p></section>\n  <section data-tab="details" data-label="Details"><p>Rows…</p></section>\n</macro-tab-selector>',
});

import { elementSpec } from '../element-spec';
import { BUTTON_SIZES, BUTTON_VARIANTS } from './button';

export const MENU_SPEC = elementSpec({
  tag: 'macro-menu',
  component: 'Dropdown',
  summary:
    'A button that opens a menu of actions. Items are plain `<option>` children, grouped by `<optgroup label>` and separated by `<hr>`.',
  properties: {
    label: {
      kind: 'string',
      description:
        "The trigger button's text, or its accessible name when the `trigger` slot holds an icon.",
    },
    variant: {
      kind: 'string',
      values: BUTTON_VARIANTS,
      description: "The trigger button's variant. Default `secondary`.",
    },
    size: {
      kind: 'string',
      values: BUTTON_SIZES,
      description: "The trigger button's size. Default `md`.",
    },
    placement: {
      kind: 'string',
      values: ['bottom-start', 'bottom-end', 'top-start', 'top-end'],
      description: 'Where the menu opens. Default `bottom-start`.',
    },
    disabled: { kind: 'boolean', description: 'The trigger is not available.' },
    open: {
      kind: 'boolean',
      reflect: true,
      description: 'The menu is open.',
    },
  },
  slots: {
    '': '`<option value="…">` items (`disabled` ones cannot be chosen), `<optgroup label="…">` groups and `<hr>` separators.',
    trigger: "Replaces the trigger button's content, e.g. an icon.",
  },
  events: {
    choose: 'The person chose an item; `detail.value` is its `value`.',
    openchange: 'The menu opened or closed; `open` holds which.',
  },
  example:
    '<macro-menu label="Export">\n  <option value="csv">CSV</option>\n  <option value="pdf">PDF</option>\n  <hr>\n  <option value="delete">Delete…</option>\n</macro-menu>',
});

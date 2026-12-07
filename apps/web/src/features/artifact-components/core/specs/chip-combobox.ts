import { elementSpec } from '../element-spec';

export const CHIP_COMBOBOX_SPEC = elementSpec({
  tag: 'macro-chip-combobox',
  component: 'ChipCombobox',
  summary:
    'A field holding several short values as removable chips, picked from suggestions as the person types (and, with `allow-custom`, typed freely). Suggestions are plain `<option>` children.',
  formAssociated: true,
  properties: {
    value: {
      kind: 'json',
      reflect: true,
      description:
        'The chosen values, as an array of strings in the order added, e.g. `["design","web"]` (the attribute is JSON). Changes as the person adds or removes chips. Default `[]`.',
    },
    allowCustom: {
      kind: 'boolean',
      description:
        'Typed text becomes a value too: Enter, a comma, a semicolon or leaving the field adds it. Without it only suggestions can be added.',
    },
    placeholder: {
      kind: 'string',
      description: 'Shown in the empty field while no chip is chosen.',
    },
    maxOptions: {
      kind: 'number',
      description: 'Most suggestions listed at once. Default 8.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    name: {
      kind: 'string',
      description:
        'Field name in a `<form>`; submits the values joined with commas (`design,web`), or nothing when empty.',
    },
    label: {
      kind: 'string',
      description:
        'Accessible name of the text field, e.g. `Tags`. Default `Add values`.',
    },
  },
  slots: {
    '': 'Suggestions, best first: `<option value="…">Label</option>`; typing filters them by label. `disabled` options are left out. A chosen value no option describes shows as itself.',
  },
  events: {
    change:
      'The person added or removed a chip; `value` holds the array of values.',
  },
  example:
    '<macro-chip-combobox name="tags" label="Tags" placeholder="Add tags" allow-custom>\n  <option value="design">Design</option>\n  <option value="web">Web</option>\n</macro-chip-combobox>',
});

import { elementSpec } from '../element-spec';

export const BUTTON_VARIANTS = [
  'primary',
  'accent',
  'secondary',
  'outline',
  'ghost',
  'value',
  'row',
  'danger',
  'danger-ghost',
  'success',
  'link',
] as const;

export const BUTTON_SIZES = [
  'xs',
  'sm',
  'md',
  'lg',
  'xl',
  'icon-xs',
  'icon-sm',
  'icon-md',
  'icon-lg',
  'icon-xl',
] as const;

export const BUTTON_SPEC = elementSpec({
  tag: 'macro-button',
  component: 'Button',
  summary:
    'An action. Its children are the label; use an anchor (`<a>`) to navigate instead.',
  properties: {
    variant: {
      kind: 'string',
      values: BUTTON_VARIANTS,
      description:
        '`primary` (default) for solid emphasis, `accent` for the theme color, `secondary`/`outline`/`ghost` for quieter actions, `danger` for destructive ones.',
    },
    size: {
      kind: 'string',
      values: BUTTON_SIZES,
      description:
        '`xs`–`xl` for labelled buttons (24–48px), `icon-*` for square icon-only ones. Default `md`.',
    },
    finish: {
      kind: 'string',
      values: ['flat', 'raised'],
      description: '`raised` adds the elevated edge; `flat` drops it.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    loading: {
      kind: 'boolean',
      description: 'Shows a spinner and blocks clicks, keeping the width.',
    },
    fullWidth: { kind: 'boolean', description: 'Fills its container.' },
    tooltip: { kind: 'string', description: 'Text shown on hover and focus.' },
    label: {
      kind: 'string',
      description: 'Accessible name, required for icon-only buttons.',
    },
    type: {
      kind: 'string',
      values: ['button', 'reset'],
      description:
        '`reset` resets the `<form>` it is in. Default `button`. Artifact pages cannot submit forms: handle `click` and read the form with `new FormData(form)`.',
    },
  },
  slots: { '': 'The label: text, an icon, or both.' },
  events: {
    click: 'A person pressed it (never while disabled or loading).',
  },
  example:
    '<macro-button variant="accent" tooltip="Saves the draft">Save</macro-button>',
});

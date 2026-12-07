import { elementSpec } from '../element-spec';
import { BUTTON_SIZES, BUTTON_VARIANTS } from './button';

export const HOLD_BUTTON_SPEC = elementSpec({
  tag: 'macro-hold-button',
  component: 'HoldButton',
  summary:
    'A button that acts only after it is held down, for irreversible actions people could trigger by accident. A fill sweeps across while held; letting go early resets it. Say "Hold" in the label.',
  properties: {
    duration: {
      kind: 'number',
      description: 'How long it must be held, in milliseconds. Default 1500.',
    },
    variant: {
      kind: 'string',
      values: BUTTON_VARIANTS,
      description: 'As on `macro-button`; usually `danger`. Default `primary`.',
    },
    size: {
      kind: 'string',
      values: BUTTON_SIZES,
      description: 'As on `macro-button`. Default `md`.',
    },
    finish: {
      kind: 'string',
      values: ['flat', 'raised'],
      description: '`raised` adds the elevated edge; `flat` drops it.',
    },
    disabled: { kind: 'boolean', description: 'Not available.' },
    tooltip: { kind: 'string', description: 'Text shown on hover and focus.' },
    label: {
      kind: 'string',
      description: 'Accessible name, required for icon-only buttons.',
    },
  },
  slots: { '': 'The label: text, an icon, or both.' },
  events: {
    hold: 'The person held it for the full `duration` (pointer, or Space/Enter held down).',
  },
  example:
    '<macro-hold-button variant="danger" duration="2000">Hold to delete</macro-hold-button>',
});

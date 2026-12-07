import { elementSpec } from '../element-spec';

export const HOTKEY_SPEC = elementSpec({
  tag: 'macro-hotkey',
  component: 'Hotkey',
  summary:
    "A keyboard shortcut shown the way the viewer's system writes it (⌘⇧K on a Mac, CtrlShiftK elsewhere). Display only: it does not listen for the keys.",
  properties: {
    shortcut: {
      kind: 'string',
      description:
        'Keys joined by `+`: modifiers `cmd`/`meta`, `ctrl`, `shift`, `opt`, then the key, e.g. `cmd+shift+k`, `enter`, `arrowup`.',
    },
    theme: {
      kind: 'string',
      values: [
        'base',
        'muted',
        'extraMuted',
        'subtle',
        'disabled',
        'accent',
        'accentFill',
        'current',
        'reverse',
      ],
      description:
        'Draws it as a small outlined keycap in that color. Unset: plain text.',
    },
    showPlus: {
      kind: 'boolean',
      description: 'Puts `+` between the keys.',
    },
    lowercase: {
      kind: 'boolean',
      description: 'Lowercase letters (default uppercase).',
    },
  },
  example: '<macro-hotkey shortcut="cmd+k" theme="muted"></macro-hotkey>',
});

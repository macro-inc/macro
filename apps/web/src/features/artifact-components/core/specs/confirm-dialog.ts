import { elementSpec } from '../element-spec';

export const CONFIRM_DIALOG_SPEC = elementSpec({
  tag: 'macro-confirm-dialog',
  component: 'ConfirmDialog',
  summary:
    'Asks the person to confirm an action, with Cancel and a confirm button. A modal dialog on desktop, a bottom sheet on phones. It closes itself when either is chosen.',
  properties: {
    open: {
      kind: 'boolean',
      reflect: true,
      description: 'Shown. Set it to ask; it clears when the person answers.',
    },
    heading: {
      kind: 'string',
      description: 'The question, e.g. `Archive 3 projects?`.',
    },
    tone: {
      kind: 'string',
      values: ['default', 'danger', 'success'],
      description:
        "The confirm button's color: `danger` for destructive actions. Default `default`.",
    },
    confirmLabel: {
      kind: 'string',
      description: 'The confirm button. Default `Confirm`.',
    },
    cancelLabel: {
      kind: 'string',
      description: 'The cancel button. Default `Cancel`.',
    },
    position: {
      kind: 'string',
      values: ['center', 'top'],
      description: 'Where it sits on desktop. Default `center`.',
    },
  },
  slots: { '': 'The explanation under the heading.' },
  events: {
    confirm: 'The person confirmed.',
    cancel: 'The person cancelled (Cancel, Escape, or a click outside).',
  },
  methods: {
    show: 'Opens it.',
    close: 'Closes it without an answer (no event).',
  },
  example:
    '<macro-confirm-dialog heading="Archive project?" tone="danger" confirm-label="Archive">\n  It moves to Archive; you can restore it later.\n</macro-confirm-dialog>',
});

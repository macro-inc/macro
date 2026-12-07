import { elementSpec } from '../element-spec';

export const DELETE_DIALOG_SPEC = elementSpec({
  tag: 'macro-delete-dialog',
  component: 'DeleteDialog',
  summary:
    'Confirms a deletion, optionally making the person type a phrase first. A modal dialog on desktop, a bottom sheet on phones. It closes itself when the person deletes or cancels.',
  properties: {
    open: {
      kind: 'boolean',
      reflect: true,
      description: 'Shown. Set it to ask; it clears when the person answers.',
    },
    heading: {
      kind: 'string',
      description: 'The question, e.g. `Delete "Q3 plan"?`.',
    },
    confirmationPhrase: {
      kind: 'string',
      description:
        'When set, Delete stays disabled until the person types exactly this.',
    },
    deleteLabel: {
      kind: 'string',
      description: 'The delete button. Default `Delete`.',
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
  slots: { '': 'What deleting does, under the heading.' },
  events: {
    delete:
      'The person chose Delete; `detail.confirmation` is the phrase they typed (empty without `confirmation-phrase`).',
    cancel: 'The person cancelled (Cancel, Escape, or a click outside).',
  },
  methods: {
    show: 'Opens it, with the typed phrase cleared.',
    close: 'Closes it without an answer (no event).',
  },
  example:
    '<macro-delete-dialog heading="Delete workspace?" confirmation-phrase="delete">\n  Every page in it is deleted for everyone.\n</macro-delete-dialog>',
});

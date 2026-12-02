export default {
  title: 'Invite an agent',
  description:
    'A teammate with its own computer and mailbox. It works on its own in Macro and asks you only when it needs a person.',
  steps: 'Steps',
  stepName: 'Name',
  stepConfirm: 'Confirm',
  stepOf: 'Step {{step}} of {{count}}',
  stepNamed: '{{name}} · {{step}} of {{count}}',
  payAsItWorks: 'Pay as it works',
  name: 'Name',
  nameHint: 'You can rename it any time.',
  namePlaceholder: 'Macronaught',
  nameRequired: 'Give your agent a name to continue.',
  nameTooLong: {
    one: 'Use at most {{count}} character',
    other: 'Use at most {{count}} characters',
  },
  computer: 'Computer',
  computerSpecs: '{{vcpus}} vCPU · {{memory}} GB · {{disk}} GB',
  computerOnlyIt: 'Only {{name}} uses it; you can watch or take over.',
  computerFailed: "Couldn't load the computer's price.",
  modelUsage: 'Model usage',
  modelUsagePrice: 'API prices, per token',
  computerUsage: 'Computer time',
  computerUsagePrice: 'Per minute, while awake',
  payAsItWorksDetail:
    'Pay as it works. No seat fee, no hourly rate; its computer sleeps while it waits.',
  payWith: 'Pay with',
  card: '{{brand}} •••• {{last4}}',
  cardUnnamed: 'Card •••• {{last4}}',
  noCard: 'No card on file',
  updateCard: 'Update card',
  worksOnItsOwn:
    'It works on its own; it asks you only when a person must act (a CAPTCHA, a missing login).',
  back: 'Back',
  next: 'Next',
  add: 'Add agent',
  adding: 'Adding…',
  tryAgain: 'Try again',
  declined:
    'Your card was declined. Nothing was charged. Update the card, then Try again.',
  noRoom:
    "There's no room for a new computer right now. Nothing was charged. Try again in a few minutes.",
  addedNotOpened:
    "{{name}} was added, but its DM didn't open. Use Add agent to open it.",
  noComputer: 'No computer is on sale right now. Try again later.',
  notAllowed: 'Only team owners and admins can invite agents.',
};

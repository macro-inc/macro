/**
 * A shared routine template opened as someone's new routine: the review
 * above its page, the author's suggested values, and the message card.
 */
export default {
  // {{name}} is the template's author.
  fromTemplateHeading: 'From {{name}}’s template',
  pickRemaining: {
    one: 'Pick {{count}} thing of yours to create it',
    other: 'Pick {{count}} things of yours to create it',
  },
  pickFirst: {
    one: 'Pick {{count}} thing of yours first',
    other: 'Pick {{count}} things of yours first',
  },
  readyToCreate: 'Ready to create',
  suggestionsSummary: {
    one: '{{count}} value is {{name}}’s suggestion. Keep it or change it to yours.',
    other:
      '{{count}} values are {{name}}’s suggestions. Keep them or change them to yours.',
  },
  keepAll: 'Keep all suggestions',
  keep: 'Keep',
  toPick: 'To pick',
  suggestedBy: 'Suggested by {{name}}',
  filledIn: 'Filled in for you',
  // {{item}} is a kind of item with its article: "a document", "a channel".
  privatePick: '{{name}}’s pick is private to them. Pick {{item}} of yours.',
  pickItem: 'Pick {{item}}',
  watchedChannels: 'Channels it watches',
  watchedDocuments: 'Documents it watches',
  watchedTasks: 'Tasks it watches',
  watchedEmail: 'Email threads it watches',
  watchedCalls: 'Calls it watches',
  watchedItems: 'Items it watches',
  whenItRuns: 'When it runs',
  chooseInTrigger: 'Choose yours in the trigger below',
  pickTimeInTrigger: 'Pick a time in the trigger below',
  aiDecidesWhether: 'AI decides whether',
  mentions: 'Mentions {{name}}',
  mentionDetail: 'In the instructions; edit them to mention yours',
  scopeDetail: 'The ones you can open; change them in the trigger below',
  timeZoneNote: 'Runs in your time zone ({{zone}})',
  leftOutNote:
    'Left out {{name}}, {{item}} you can’t open; its name stays as text',
  // {{label}} is the knob's label, {{name}} the author.
  knobYoursNote: '{{label}}: you instead of {{name}}',
  mentionYoursNote: 'Mentions you instead of {{name}}',
  suggestedNote: 'Suggested by the template. Keep it, or change it to yours.',
  suggestedKnobLabel:
    '{{label}}: {{value}}, suggested by the template. Keep or change it',
  viewTemplate: 'View template',
  openRoutine: 'Open routine',
  cannotOpen: 'This template can’t be opened in this version of Macro.',
};

/** A shared routine template opened as someone's new routine, and its card. */
export default {
  // {{name}} is the template's author.
  fromTemplateHeading: 'From {{name}}’s template',
  valuesInferred: {
    one: '{{count}} template value inferred from your workspace',
    other: '{{count}} template values inferred from your workspace',
  },
  // {{inferred}} is valuesInferred.
  attentionSummary: {
    one: '{{inferred}}, {{count}} requires your attention',
    other: '{{inferred}}, {{count}} require your attention',
  },
  // {{inferred}} is valuesInferred; {{count}} values the person filled in.
  filledSummary: {
    one: '{{inferred}}, {{count}} filled in by you',
    other: '{{inferred}}, {{count}} filled in by you',
  },
  allInferred: {
    one: 'Its {{count}} template value was inferred from your workspace',
    other: 'All {{count}} template values inferred from your workspace',
  },
  fillIn: {
    one: 'Fill in {{count}} value to create it',
    other: 'Fill in {{count}} values to create it',
  },
  // Missing values, by the field that takes them.
  watchedChannels: 'Channels it watches',
  watchedDocuments: 'Documents it watches',
  watchedTasks: 'Tasks it watches',
  watchedEmail: 'Email threads it watches',
  watchedCalls: 'Calls it watches',
  watchedItems: 'Items it watches',
  watchedProjects: 'Projects it watches',
  whenItRuns: 'When it runs',
  // {{item}} is a placeholder's text: "Missing document".
  missingMention: '{{item}} in the instructions',
  // {{step}} is the Ask AI step's number on the page.
  missingAgent: 'Agent for step {{step}}',
  createRoutine: 'Create routine',
  creating: 'Creating…',
  viewTemplate: 'View template',
  openRoutine: 'Open routine',
  // Who shared a template, when their name isn't known.
  someone: 'Someone',
  cannotOpen: 'This template can’t be opened in this version of Macro.',
};

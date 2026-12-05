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
  // A new version of the template a routine was made from, offered to the
  // routine's owner. {{name}} is the template's name.
  updateAvailable: 'An update to {{name}} is available',
  updateAvailableDetail:
    'Review what changed. Your values are kept wherever the update still has them.',
  reviewUpdate: 'Review update',
  ignoreUpdate: 'Ignore',
  ignoreFailed: 'Could not ignore the update',
  // {{name}} is the template's author.
  updateHeading: 'Update from {{name}}’s template',
  updateAttention: {
    one: 'Your values are kept wherever the update still has them; {{count}} new value requires your attention',
    other:
      'Your values are kept wherever the update still has them; {{count}} new values require your attention',
  },
  updateKept: 'Your values are kept wherever the update still has them',
  fillInToUpdate: {
    one: 'Fill in {{count}} value to update it',
    other: 'Fill in {{count}} values to update it',
  },
  updateRoutine: 'Update routine',
  updating: 'Updating…',
  updated: 'Routine updated',
  loading: 'Loading…',
  routineLoadFailed: 'Unable to load this routine. Please try again.',
  // A routine_template_updated notification's text. {{name}} is the
  // template's name.
  updateNotificationBody:
    '{{name}} has a new version. Review it to accept or ignore it.',
  discardUpdateTitle: 'Discard this update?',
  discardUpdateBody:
    'Your routine stays as it is, and the update is offered again.',
};

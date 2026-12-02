export default {
  count: {
    one: '{{count}} sub-routine',
    other: '{{count}} sub-routines',
  },
  toggle: {
    one: 'Show or hide {{count}} sub-routine',
    other: 'Show or hide {{count}} sub-routines',
  },
  finished: { other: 'Finished: {{count}}' },
  pausedWithParent: 'Paused with the routine that created it',
  sectionTitle: 'Created by this routine',
  sectionAside: 'Paused and deleted with this routine',
  none: 'Nothing this routine created is still active.',
  showFinished: 'Show finished',
  hideFinished: 'Hide finished',
  finishedRow: 'Finished',
  pausedRow: 'Paused',
  activeRow: 'Active',
  runningRow: 'Running',
  createdBy: 'Created by {{name}}',
  createdByGone: 'Created by another routine',
  keep: 'Keep as my routine',
  kept: 'Kept as your routine',
  deleteNote: {
    one: 'The {{count}} routine it created will be deleted too.',
    other: 'The {{count}} routines it created will be deleted too.',
  },
  runCreated: 'Created or spawned again',
  definitionLabel: 'Sub-routine {{name}}',
  nameLabel: 'Sub-routine name',
  namePlaceholder: 'Sub-routine name',
  changeIcon: 'Change sub-routine icon',
  onceDynamic: 'Once · dynamic time',
  onceDynamicDetails: 'Runs once, at the time the step that starts it gives',
  onceAfterMinutes: {
    one: 'Once · {{count}} min later',
    other: 'Once · {{count}} min later',
  },
  onceAfterHours: {
    one: 'Once · {{count}} hour later',
    other: 'Once · {{count}} hours later',
  },
  onceAfterDetails:
    'Runs once, this long after it starts, unless the step that starts it gives a time',
  repeats: 'Repeats · {{schedule}}',
  repeatsDetails:
    'Repeats on its schedule, in {{timezone}}, until it is paused or deleted',
  once: 'Once',
  repeating: 'Repeats',
  startedByEvent: 'On an event',
  inputs: 'Started with',
  unreadable:
    'Its steps can’t be shown here. Show the code of the step that starts it.',
  notSpawned: 'Sub-routines no step starts yet',
  unnamed: 'Unnamed routine',
  inlineNote:
    'Created in this step’s code. Ask AI to define it as a sub-routine to change it here.',
};

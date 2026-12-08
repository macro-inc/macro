export default {
  enableTitle: 'Enable calendar',
  enableContent:
    'Macro can now sync your calendar. Grant calendar access for {{email}} to turn it on.',
  enableAction: 'Grant access',
  // common.notNow's other prompts (calls, WhatsApp) aren't translated yet.
  notNow: 'Not now',
  // A calendar that used to sync and lost its access.
  stoppedTitle: 'Calendar stopped syncing',
  stoppedContent: 'Reconnect {{email}} to show its events in Macro again.',
  stoppedAction: 'Reconnect',
  // The device is in another time zone than the person's own.
  timeZoneTitle: 'Update your time zone?',
  timeZoneContent:
    'This device is on {{device}} time. Your agents, routines and new events use {{current}} time.',
  timeZoneAction: 'Use {{device}} time',
  timeZoneSaveFailed: 'Could not save your time zone',
};

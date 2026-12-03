/** The sidebar in a DM with an agent teammate: its tasks, computer, mail, access and costs. */
export default {
  label: '{{name}}’s details',
  show: 'Show teammate details',
  hide: 'Hide teammate details',
  panes: 'Teammate details',
  statusOnline: 'Online',
  statusNotAdded: 'Not added yet',
  draftTitle: 'Nothing here yet',
  draftDescription:
    'Its tasks, computer, mail, access and costs show here once it is added.',
  loading: 'Loading',
  retry: 'Try again',
  adminsOnly: 'Only team owners and admins can see this.',

  tasks: 'Tasks',
  computer: 'Computer',
  mail: 'Mail',
  access: 'Access',
  costs: 'Costs',

  tasksFailed: 'Tasks couldn’t be loaded.',
  tasksEmpty: 'No tasks yet',
  tasksEmptyDescription: 'Tasks assigned to {{name}} show here.',

  computerSize: 'Machine',
  /** A teammate's computer comes in one size: no size name. */
  machineSpecs: '{{cpus}} vCPU · {{memory}} GB memory · {{disk}} GB disk',
  computerReleased: 'No computer',
  computerReleasedDescription:
    '{{name}}’s computer was deleted. Its tasks and mail are still here.',
  screenUnavailable: 'Screen not available',
  screenUnavailableDescription:
    'The computer isn’t connected, or you can’t view it.',
  openScreen: 'Open screen in a split',

  mailAddress: 'Address',
  mailEmpty: 'No mail yet',
  mailEmptyDescription: 'Mail sent to {{address}} shows here.',
  mailNoMailbox: 'No mailbox yet',
  mailNoMailboxDescription:
    '{{name}} gets an address the first time it uses mail.',
  mailFailed: 'Mail couldn’t be loaded.',
  mailBack: 'Back to mail',
  mailFrom: 'From',
  mailTo: 'To',
  mailNoSubject: '(no subject)',
  mailSent: 'Sent',
  mailDate: 'Date',
  mailMore: 'Show older mail',
  copyAddress: 'Copy address',

  passwords: 'Passwords',
  passwordItem: 'Password',
  waitingCount: { one: '{{count}} waiting', other: '{{count}} waiting' },
  accessFailed: 'Access couldn’t be loaded.',
  passwordsEmpty: '{{name}} can’t use any passwords yet.',
  wantsView: 'Asks to use',
  wantsEdit: 'Asks to use and edit',
  canView: 'Can use',
  canEdit: 'Can use and edit',
  createdIt: 'Created it',
  revokeItem: 'Revoke access to {{name}}',
  channels: 'Channels',
  channelsEmpty: '{{name}} isn’t in any channels you can see.',
  untitledChannel: 'Untitled channel',

  monthToDate: 'This month',
  costsPerDay: 'Per day',
  costsEmpty: 'No usage this month',
  costsFailed: 'Costs couldn’t be loaded.',
  costsCounted: '{{amount}} counted against the AI allowance',
  costsNote: 'Actual AI model usage at API prices.',
};

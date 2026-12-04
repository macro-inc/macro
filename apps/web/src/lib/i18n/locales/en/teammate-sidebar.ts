/** The sidebar in a DM with an agent teammate: its tasks, computer, mail, access and costs. */
export default {
  label: '{{name}}’s details',
  show: 'Show teammate details',
  hide: 'Hide teammate details',
  panes: 'Teammate details',
  statusOnline: 'Online',
  /** Online, in a listening session: hearing its computer's sound. */
  statusListening: 'Online · Listening',
  statusNotAdded: 'Not added yet',
  draftTitle: 'Nothing here yet',
  draftDescription:
    'Its tasks, computer, mail, access and costs show here once it is added.',
  loading: 'Loading',
  retry: 'Try again',
  adminsOnly: 'Only team owners and admins can see this.',
  actionsFor: 'Actions for {{name}}',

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
  /** How the teammate's browser reaches the web. */
  network: 'Network',
  /** `country` is an ISO 3166-1 alpha-2 code, e.g. US. */
  networkResidentialIn: 'Residential ({{country}})',
  networkResidential: 'Residential',
  networkDirect: 'Direct',
  networkDirectNoResidentialIp: 'Direct, no residential IP free',
  networkDirectUnreachable: 'Direct, Macro unreachable',
  networkDirectProbeFailed: 'Direct, residential proxy failed',
  networkDirectForwarderExited: 'Direct, proxy forwarder stopped',

  mailAddress: 'Address',
  mailEmpty: 'No mail yet',
  mailEmptyDescription: 'Mail sent to this address shows here.',
  /** Rare and brief: a mailbox is set up when the teammate is added. */
  mailSettingUp: 'Setting up {{name}}’s mailbox…',
  mailSetupFailed: 'Couldn’t set up {{name}}’s mailbox',
  /** `when` reads like "in 5 minutes". */
  mailSetupRetry: '{{reason}}. Trying again {{when}}.',
  mailFailureLimit: 'The mail provider’s mailbox limit is reached',
  mailFailureUnavailable: 'The mail provider isn’t answering',
  mailFailureRejected: 'The mail provider refused the mailbox',
  mailFailureKey: 'The mail provider refused Macro’s key',
  mailFailureOff: 'Agent teammates are off for this team',
  mailFailureInternal: 'Something went wrong on our side',
  mailFailed: 'Mail couldn’t be loaded.',
  mailBack: 'Back to mail',
  mailFrom: 'From',
  mailTo: 'To',
  mailNoSubject: '(no subject)',
  mailSent: 'Sent',
  mailDate: 'Date',
  mailMore: 'Show older mail',
  /** A send the agent queued past its send cap; `time` is when it goes out. */
  mailQueued: 'Queued, sends at {{time}}',
  /** A send the mail provider refused for good. */
  mailNotSent: 'Not sent',
  /** The mail provider's pattern match says the mail may try to instruct the agent. */
  mailInjectionRisk: 'Possible prompt injection',
  /** An opened message that left the mailbox, e.g. a queued send that went out. */
  mailGone: 'This message is no longer in the mailbox.',
  mailShowQuoted: 'Show quoted text',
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
  accountManager: 'Account manager',

  changePicture: 'Change {{name}}’s picture',
  editPictureTitle: 'Picture',
  savePicture: 'Save',
  cancelPicture: 'Cancel',
  savingPicture: 'Saving…',
  pictureFailed: 'Couldn’t save the picture. Try again.',
  rename: 'Name',
  namePlaceholder: 'Name',
  renameFailed: 'Couldn’t rename {{name}}.',
  role: 'Role',
  editRole: 'Edit role',
  rolePlaceholder: 'Add role',
  roleFailed: 'Couldn’t save the role.',
};

/** Account manager requests in DMs, the request page, and the settings tab. */
export default {
  requestAction: 'Account manager',
  requestDialogTitle: 'Account manager',
  askToBeManaged: 'Ask {{name}} to manage my account',
  askToBeManagedWarning:
    '{{name}} will be able to read and organize your mail (not send it), and use your documents, tasks, channels, calendar, and databases, for 30 days, or until a week goes by unused. Change, renew or revoke it in Settings → Account Managers.',
  askToManage: 'Ask to manage {{name}}’s account',
  askToManageWarning:
    'If {{name}} approves, this account can act in theirs, limited to the access they choose.',
  requestSent: 'Request sent',
  requestFailed: 'Couldn’t send the request',
  cancel: 'Cancel',

  cardTitleManaged: '{{name}} wants to manage your account',
  cardTitleManager: '{{name}} wants you to manage their account',
  cardOwnRequestManaged: 'You asked {{name}} to manage your account',
  cardOwnRequestManager: 'You asked to manage {{name}}’s account',
  cardApprovedManaged: 'Approved. Waiting for {{name}} to start',
  cardApprovedManager:
    'Approved. Waiting for you to start managing {{name}}’s account',
  cardActiveManaged: '{{name}} manages your account',
  cardActiveManager: 'You manage {{name}}’s account',
  cardDeclined: 'This request was declined',
  cardRevoked: 'This access has ended',
  cardExpired: 'This request expired',
  cardAccessExpiredManaged: '{{name}}’s access to your account expired',
  cardAccessExpiredManager: 'Your access to {{name}}’s account expired',
  cardAccessExpiredHint: 'Ask them to renew it',
  cardUnavailable: 'This request isn’t available',
  /** The scopes a pending request asks for, as a list (`Calendar and Tasks`). */
  cardScopesRequested: 'Asks for: {{scopes}}',
  /** The scopes an active grant reaches, as a list. */
  cardScopes: 'Can use: {{scopes}}',
  cardWaiting: 'Waiting for a response',
  cardFullAccess: 'Access until {{date}}',
  /** A teammate's Access pane, when it doesn't manage the viewer's account. */
  rowNone: 'Doesn’t manage your account',
  request: 'Ask',
  cardExpires: 'Expires {{date}}',

  approve: 'Approve',
  decline: 'Decline',
  withdraw: 'Withdraw',
  renew: 'Renew',
  renewFailed: 'Couldn’t renew access',
  actionFailed: 'Something went wrong. Try again.',

  confirmTitle: 'Approve account manager',
  confirmManaged:
    '{{name}} will be able to act in your account, reaching only what you check below, never your AI chats, CRM, calls, settings, API keys, or sign-in. It lasts 30 days, or until a week goes by unused; change, renew or revoke it in Settings → Account Managers.',
  confirmManager:
    'You’ll be able to act in {{name}}’s account, reaching only what they asked for.',

  scopesLegend: 'What it can use',
  scopesRequired: 'Choose at least one.',
  scopeMailRead: 'Read mail',
  scopeMailReadDetail:
    'Read, search, organize, and draft email, and see contacts. Nothing is sent.',
  scopeMailSend: 'Send mail',
  scopeMailSendDetail: 'Send, schedule, and forward email as you.',
  scopeDocuments: 'Documents',
  scopeDocumentsDetail: 'Documents, projects, folders, and comments.',
  scopeTasks: 'Tasks',
  scopeTasksDetail: 'Tasks and task templates.',
  scopeChannels: 'Channels',
  scopeChannelsDetail:
    'Channels, direct messages, and threads, posting as you.',
  scopeCalendar: 'Calendar',
  scopeCalendarDetail: 'Calendar events, including invitations guests receive.',
  scopeDatabases: 'Databases',
  scopeDatabasesDetail: 'Databases and their rows.',

  /** Who the agent is, beyond the display name it chose. */
  identityTeam: 'Agent teammate on {{team}}',
  identityCreatedBy: 'Created by {{name}}',
  identityAddress: 'Address',
  identityTeamLabel: 'Team',
  identityCreatorLabel: 'Created by',
  identityCreatorGone: 'Unknown',

  pageTitle: 'Account manager access',
  settingsTitle: 'Account Managers',
  settingsDescription:
    'Agent accounts that can act in your account, each limited to the access you gave it. Access lasts 30 days and stops after a week unused; renew it to keep it going. Revoking stops their access immediately; anything they already created stays.',
  settingsEmpty: 'No one manages your account.',
  settingsLoadFailed: 'Couldn’t load account managers.',
  settingsGranted: 'Active since {{date}}',
  settingsLastUsed: 'Last used {{time}}',
  settingsNeverUsed: 'Not used yet',
  settingsAwaitingStart: 'Approved. Waiting for {{name}} to start.',
  editAccess: 'Edit access',
  editAccessDescription:
    'What {{name}} can use in your account. Changes apply to its next request.',
  save: 'Save',
  settingsExpires: 'Expires {{date}}',
  settingsExpired: 'Expired. Renew to let it act for you again.',
  revoke: 'Revoke',
  revokeTitle: 'Revoke account manager',
  revokeConfirm:
    '{{name}} will lose access to your account immediately. Anything it already created stays.',
  revokeFailed: 'Couldn’t revoke access',

  pastTitle: 'Past access',
  pastEmpty: 'No account manager has had access before.',
  pastLoadFailed: 'Couldn’t load past access.',
  deletedAgent: 'Deleted agent',
  loadMore: 'Load more',
  /** `{{time}}` is a date and time. */
  endedRevokedByYou: 'Revoked by you {{time}}',
  endedRevokedByAgent: 'Revoked by the agent {{time}}',
  endedRevokedAutomatically: 'Revoked automatically {{time}}',
  endedRevoked: 'Revoked {{time}}',
  endedDeclinedByYou: 'Declined by you {{time}}',
  endedDeclinedByAgent: 'Declined by the agent {{time}}',
  endedDeclined: 'Declined {{time}}',
  endedExpired: 'Expired {{time}}',
  endedReplaced: 'Replaced by a newer grant {{time}}',

  activityShow: 'Activity',
  activityHide: 'Hide activity',
  activityEmpty: 'No requests yet.',
  activityLoadFailed: 'Couldn’t load activity.',
  activityUnmatched: 'Unknown route',

  managedBy: 'Managed by {{name}}',

  teamTitle: 'Account managers',
  teamAllow: 'Allow account managers',
  teamAllowDescription:
    'Let agent accounts manage team members’ accounts when the member approves.',
  teamLoadFailed: 'Couldn’t load account managers for the team.',
  teamSaveFailed: 'Couldn’t change the setting',
  teamTurnOffTitle: 'Turn off account managers?',
  teamTurnOffBody:
    'Every agent that manages a team member’s account loses access immediately, and no one on the team can approve a new one until it’s turned back on.',
  teamTurnOff: 'Turn off',
  teamManagedEmpty: 'No one on the team is managed by an agent.',
  /** A team member's account, managed by an agent account. */
  teamManagedBy: 'managed by {{name}}',
  teamStatusActive: 'Active',
  teamStatusApproved: 'Approved, not started',
  /** Team › General: each agent teammate's multiple account management switch. */
  teamAgentsDescription:
    'An agent manages one account, and its own account can’t be managed, unless you allow it to manage multiple accounts.',
  teamAgentMultiple: 'Manage multiple accounts',
  teamAgentMultipleDescription:
    'Lets {{name}} manage several accounts and have its own account managed.',
  /** How many accounts an agent manages now. */
  teamAgentManages: {
    one: 'Manages {{count}} account',
    other: 'Manages {{count}} accounts',
  },
  /** How many account managers manage the agent's own account. */
  teamAgentManagedBy: {
    one: 'Managed by {{count}} agent',
    other: 'Managed by {{count}} agents',
  },
  teamAgentSaveFailed: 'Couldn’t change the agent’s setting',
};

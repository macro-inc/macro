export default {
  mailboxSettings: 'Mailbox settings',
  mailboxSettingsFor: 'Mailbox settings for {{email}}',
  serversSummary: 'Incoming {{incoming}} · Outgoing {{outgoing}}',
  alwaysSynced: 'Always synced',
  assignedRole: 'Role: {{role}}',
  inboxConnected: 'Inbox connected',
  inboxReconnected: 'Inbox reconnected',
  mailboxBusy: 'Mailbox is busy, try again.',
  messageTooLarge: 'This message is too large to open in Macro (over 25 MB).',
  useAppPassword: 'Use an app password instead',
  googlePermissions: 'Keep email access enabled on Google’s permission screen.',
  personRequired: 'Sign in as yourself to connect this inbox.',
  addressUnverified:
    'Connect a verified address associated with your Macro account.',
  providerConflict: 'This address already has an inbox connection.',
  connectionChanged:
    'This inbox changed while you were connecting. Close this window and open it again.',
  disabled: 'New IMAP connections are temporarily unavailable.',
  credentialsRejected:
    'Sign-in was rejected. Check your username and app password.',
  dnsUnavailable:
    'Could not find the mail server. Check the server name and try again.',
  tcpUnavailable:
    'Could not reach the mail server. Check its port and try again.',
  tlsUnavailable:
    'Could not establish a secure connection. Check the server name and TLS settings.',
  timedOut:
    'The mail server took too long to respond. Try again in a few minutes.',
  invalidSettings:
    'Check the server names, ports and usernames, then try again.',
  throttled: 'Too many attempts. Wait a few minutes before trying again.',
  connectionUnavailable:
    'Could not verify the connection. Check the server settings and try again.',
  incoming: 'Incoming mail (IMAP)',
  outgoing: 'Outgoing mail (SMTP)',
  reconnect: 'Reconnect inbox',
  reconnectAction: 'Reconnect',
  discovering: 'Finding server settings…',
  connectInbox: 'Connect inbox',
  serverName: 'Server name',
  connection: 'Connection',
  username: 'Username',
  emailAddress: 'Email address',
  addressHint:
    'Enter the address of the inbox to connect. Macro looks up its mail servers.',
  serverSettings: 'Server settings',
  appPasswordHelp: 'Create an app password',
  password: 'Password or app password',
  separatePassword: 'Use a separate outgoing password',
  outgoingPassword: 'Outgoing password',
  tlsPort: '{{port}} (SSL/TLS)',
  startTlsPort: '{{port}} (STARTTLS)',
  continue: 'Continue',
  continueWith: 'Continue with {{provider}}',
  noMailbox:
    '{{provider}} does not provide a mailbox Macro can connect to directly.',
  connectsToServer: 'Macro will sign in to {{server}} to read and send mail.',
  connectsToServers:
    'Macro will sign in to {{incoming}} to read mail and {{outgoing}} to send it.',
  roleInbox: 'Inbox',
  roleSent: 'Sent',
  roleDrafts: 'Drafts',
  roleArchive: 'Archive',
  roleTrash: 'Trash',
  roleJunk: 'Junk',
  roleOther: 'Other',
  automaticRole: 'Automatic ({{role}})',
  readFailed: 'Mail settings could not be loaded.',
  settingsChanged:
    'This inbox changed. Review the current settings and save again.',
  invalidFolders:
    'Choose one folder for each role. The inbox must stay included.',
  saveFailed: 'Could not save mail settings. Try again.',
  loadingSettings: 'Loading settings…',
  folders: 'Folders',
  foldersPending: 'Folders will appear after the first sync.',
  outsideSync: 'Outside the latest sync',
  serverDraftsNotSynced: 'Server drafts are not synced to Macro.',
  role: 'Role',
  syncFolder: 'Sync folder',
  saveSettings: 'Save settings',
  setupInstructions: '{{provider}} setup instructions',
  mailProvider: 'Mail provider',
  unsyncedFolders: {
    one: '{{count}} included folder was outside the last sync. Macro syncs up to 200 physical folders and prioritizes the inbox and assigned roles.',
    other:
      '{{count}} included folders were outside the last sync. Macro syncs up to 200 physical folders and prioritizes the inbox and assigned roles.',
  },
  roleFor: 'Role for {{folder}}',
  syncNamedFolder: 'Sync {{folder}}',
};

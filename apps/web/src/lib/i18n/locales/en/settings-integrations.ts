export default {
  // Shown on Agents, agent sessions, Home and at the top of Settings →
  // Integrations while a service the user's connections go through has an
  // outage and the server sent no text of its own
  connectionsOutage:
    'We are currently experiencing an upstream issue with third party AI connections (MCPs).',
  // Shown on the same surfaces, listing the apps (comma-separated names) the
  // user connected through a setup Macro no longer runs, which they can
  // connect again from the card on Settings → Integrations
  previousAppsNotice:
    'Reauthenticate apps from your previous setup in Settings → Integrations: {{apps}}.',
  // The card on Settings → Integrations listing those apps (its name)
  previousAppsTitle: 'Apps from your previous setup',
  // The card's heading: how many of its apps can be connected again now
  previousAppsReauthTitle: {
    one: 'You need to reauthenticate {{count}} app',
    other: 'You need to reauthenticate {{count}} apps',
  },
  // The card's heading when only email and calendar apps are left
  previousAppsEmailTitle: 'Set up your email and calendar again',
  // The action on an app of the card: connects it again, in place
  reauthenticate: 'Reauthenticate',
  reauthenticateNamed: 'Reauthenticate {{app}}',
  // On an app of the card that Macro no longer offers
  previousAppsUnavailable: 'No longer available in Macro',
  // The action on an email or calendar app of the card, which Macro now
  // syncs itself: opens Settings → Email
  previousAppsUseEmail: 'Open Settings → Email',
  // The card's dismiss button, and the confirmation it asks for
  previousAppsDismiss: 'Dismiss',
  previousAppsDismissTitle: 'Dismiss this list?',
  previousAppsDismissBody:
    "It won't come back. You can still connect any app from Integrations.",
  previousAppsDismissConfirm: 'Dismiss',
  previousAppsDismissFailed: "Couldn't dismiss the list",
  // The failure toast for connecting an app when the server reports that the
  // provider it goes through is down or throttling
  connectUnavailable:
    '{{name}} can’t be connected right now. Try again in a few minutes.',
  // The failure toast for connecting an app when the connection service
  // refuses how Macro asked: a problem on Macro's side
  connectMisconfigured:
    '{{name}} can’t be connected right now; we’re looking into it.',
  // The failure toast for connecting an app when the user's consent was
  // declined or expired, so connecting again can work
  connectAgain: '{{name}} wasn’t connected. Try connecting it again.',
  // The failure toast for signing in to a custom MCP server that does not
  // support OAuth discovery or registration
  connectOAuthNotSupported:
    '{{name}} doesn’t support OAuth sign-in. Configure an API key instead.',
  // A line on a connection or catalog app whose app is having problems; it
  // stays usable (and connectable). {{app}} is the app's name
  noticeOutage: '{{app}} is having problems right now. Calls may fail.',
  // A line on a connection that still works but should be connected again to
  // move to how Macro now connects the app
  noticeUpgradeAvailable:
    'A new {{app}} connection is available. Reconnect to keep everything working.',
  // A line on a connection that no longer works until it is connected again
  noticeMustReconnect: 'Reconnect {{app}} to keep using it.',
  // A line on a catalog app that is listed but can't be connected
  noticeUnavailable: '{{app}} can’t be connected right now.',
  // The status of a catalog app that is listed but can't be connected
  statusUnavailable: 'Unavailable',
  // The status of a catalog app whose only way of connecting is down for now
  statusTemporarilyUnavailable: 'Temporarily unavailable',
  // The action that connects an app again, on a connection with a notice
  reconnect: 'Reconnect',
  // The accessible name of that action
  reconnectNamed: 'Reconnect {{app}}',
  // Who serves a connection, shown on its detail page and when hovering a
  // row's provider: Macro, a third party, or Custom ({{source}} is its name)
  servedBy: 'Served by {{source}}',
  // The provider of a server the user added themselves (by URL), as the
  // Integrations list names it beside Macro and third parties
  customSource: 'Custom',
  // The heading of the notice on a connection a third party manages
  // ({{party}} is that party: a service such as Nango, or a server's address)
  thirdPartyTitle: 'Managed by a third party ({{party}})',
  // The notice's text for a connection kept by a third-party service
  thirdPartyStoredBody:
    'Your {{app}} connection and its access are stored and handled by {{party}}, not by Macro.',
  // The heading of the notice on a server the user added themselves (by URL)
  customTitle: 'Custom server',
  // The notice's text for a server the user added themselves ({{party}} is
  // its address)
  customBody:
    'You added this server yourself. Your {{app}} connection goes straight to {{party}}, not through Macro.',
  // The title of the step before connecting an app a third party manages
  connectThirdPartyTitle: 'Connect {{app}}',
  // The button that goes on to connect, after that notice
  connectThirdPartyContinue: 'Continue',
  // Section heading on Settings → Integrations → GitHub for pull request behavior
  githubPullRequests: 'Pull requests',
  // Row label choosing where clicking a GitHub pull request opens
  githubPullRequestClick: 'When clicking a GitHub pull request',
  // Helper text under that row
  githubPullRequestClickDescription:
    'Choose whether pull requests open in Macro or directly on GitHub.',
  // Option to open pull requests in Macro's native PR view (default)
  githubPullRequestOpenInMacro: 'Open in Macro',
  // Option to open pull requests directly on github.com
  githubPullRequestOpenOnGithub: 'Open on GitHub',
  // The confirmation for disconnecting a connection: its title, its text
  // ({{app}} is the app's or server's name) and its button
  disconnectTitle: 'Disconnect from Macro',
  disconnectBody: 'Disconnect {{app}}?',
  disconnectConfirm: 'Disconnect',
  // The confirmation for GitHub, whose connection is the account link
  disconnectGithubBody:
    'Disconnect GitHub? This unlinks your GitHub account from Macro, which pull request features also use.',
  // The confirmation for removing a server or connector that isn't connected
  removeTitle: 'Remove',
  removeBody: 'Remove {{app}}?',
  removeConfirm: 'Remove',
  // Toasts on a connection's actions ({{name}} is the app's name)
  connectedToast: '{{name}} connected',
  connectFailed: 'Failed to connect {{name}}',
  disconnectFailed: 'Failed to disconnect',
  disconnectGithubFailed: 'Failed to disconnect GitHub',
  removeFailed: 'Failed to remove',
  updateConnectorFailed: 'Failed to update connector',
  updateServerFailed: 'Failed to update server',
  updateApiKeyFailed: 'Failed to update API key',
  apiKeyUpdated: 'API key updated',
  addServerFailed: 'Failed to add server',
  findSlackChannelsFailed: 'Failed to find Slack channels',
  importSlackChannelsFailed: 'Failed to import Slack channels',
  // A connection's status word on the list and its detail page
  statusConnected: 'Connected',
  statusDisabled: 'Disabled',
  statusOff: 'Off',
  statusPaused: 'Paused',
  statusNotConnected: 'Not connected',
  statusNeedsAttention: 'Needs attention',
  statusNeedsReconnecting: 'Needs reconnecting',
  statusReconnectRequired: 'Reconnect required',
  statusSignInRequired: 'Sign in required',
  statusMoreAccessNeeded: 'More access needed',
  // Granola connected, but its meetings aren't syncing
  statusMeetingsDontSync: 'Connected · Meetings don’t sync',
  // The provider of a connection from a third party this build doesn't know
  thirdPartySource: 'Third party',
  // Tooltips of the chips saying how agents reach an app (MCP and API stay
  // as they are)
  kindMcpTitle: 'Agents use it through an MCP server',
  kindApiTitle: 'Agents use it through the app’s API',
  // The email provider rows: what each offers, and its connect buttons
  gmailDescription:
    'Sync Gmail or Google Workspace inboxes into Email and Calendar.',
  outlookDescription:
    'Sync Outlook.com or Microsoft 365 inboxes into Email and Calendar.',
  imapDescription: 'Read and send email through your existing mail server.',
  connect: 'Connect',
  addAccount: 'Add account',
  connectGmailNamed: 'Connect a Google Workspace account',
  connectOutlookNamed: 'Connect an Outlook account',
  connectImapNamed: 'Connect an IMAP inbox',
  // The status of an email row with more than one account connected
  accountCount: { one: '{{count}} account', other: '{{count}} accounts' },
  // What the GitHub and Granola rows offer
  githubDescription:
    'Pull request reviews and status in Macro, and repository access for agents.',
  granolaDescription:
    'Import Granola meetings into Calls to make transcripts available to agents and team-level memory.',
  // The row for using Macro from AI apps through its MCP server
  macroMcpName: 'Claude Code, Codex, and ChatGPT',
  macroMcpDescription:
    'Use your Macro workspace from Claude Code, Codex, ChatGPT, Claude.ai, and IDEs through the Macro MCP server.',
  macroMcpSetUpNamed: 'Set up Macro in AI apps',
  // The row for pairing the user's computer to run coding agents
  localAgentsName: 'Coding agents on your computer',
  localAgentsDescription:
    'Pair your computer so Macro agents run on Claude Code, Codex, OpenCode, OpenClaw, or Hermes there, with each session streamed into Macro.',
  localAgentsSetUpNamed: 'Set up local agents',
  // The button on those two rows
  setUp: 'Set up',
};

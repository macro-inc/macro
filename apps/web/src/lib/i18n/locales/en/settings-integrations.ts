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
    'Reconnect apps from your previous setup in Settings → Integrations: {{apps}}.',
  // The card on Settings → Integrations listing those apps
  previousAppsTitle: 'Reconnect apps from your previous setup',
  // Beside the card's title: how many of its apps can be connected again
  previousAppsToReconnect: {
    one: '{{count}} to reconnect',
    other: '{{count}} to reconnect',
  },
  // Beside the card's title when none of its apps can be connected again
  previousAppsNothingToReconnect: 'Nothing left to reconnect',
  // On an app of the card that Macro no longer offers
  previousAppsUnavailable: 'No longer available in Macro',
  // The action on an email or calendar app of the card, which Macro now
  // syncs itself: opens Settings → Email
  previousAppsUseEmail: 'Set up in Settings → Email',
  // The card's close button, and the confirmation it asks for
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
};

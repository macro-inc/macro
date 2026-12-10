export default {
  // Shown on Agents, agent sessions, Home and at the top of Settings →
  // Integrations while our connector provider for third-party AI connections
  // (MCPs) is down
  pipedreamOutage:
    'We are currently experiencing an upstream issue with third party AI connections (MCPs).',
  // Shown in place of the outage notice to a user moved onto the new
  // connection service, listing the apps (comma-separated names) whose old
  // connections no longer count and must be connected again
  replacedConnections:
    'We replaced the service behind these connections after a long outage: {{apps}}. Reconnect them.',
  // The failure toast for connecting a catalog app while that provider is down
  pipedreamConnectFailed:
    'This connector is unavailable while we resolve an issue with a third party connections provider',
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
  // Who serves a connection, shown on its detail page and when hovering a
  // row's provider: Macro, a third party, or Custom ({{source}} is its name)
  servedBy: 'Served by {{source}}',
  // The provider of a server the user added themselves (by URL), as the
  // Integrations list names it beside Macro and third parties
  customSource: 'Custom',
  // The provider of a catalog app Macro connects to straight at the app's own
  // server (not one the user added), as the Integrations list names it
  directSource: 'Direct',
  // Who handles a custom connection, when only its app is known ({{app}} is
  // the app's name)
  appOwnServer: '{{app}}’s own server',
  // The heading of the notice on a connection a third party manages
  // ({{party}} is that party: a service such as Nango, or a server's address)
  thirdPartyTitle: 'Managed by a third party ({{party}})',
  // The notice's text for a connection kept by a third-party service
  thirdPartyStoredBody:
    'Your {{app}} connection and its access are stored and handled by {{party}}, not by Macro.',
  // The heading of the notice on a server the user added themselves
  customTitle: 'Custom server',
  // The notice's text for a server the user added themselves ({{party}} is
  // its address)
  customBody:
    'You added this server yourself. Your {{app}} connection goes straight to {{party}}, not through Macro.',
  // The heading of the notice on a catalog app Macro connects to at the
  // app's own server
  directTitle: 'Connects directly',
  // The notice's text for a catalog app Macro connects to at the app's own
  // server ({{party}} is that server, e.g. "Linear’s own server")
  directBody:
    'Your {{app}} connection goes straight to {{party}}, not through a third party.',
  // The title of the step before connecting an app a third party manages
  connectThirdPartyTitle: 'Connect {{app}}',
  // The button that goes on to connect, after that notice
  connectThirdPartyContinue: 'Continue',
};

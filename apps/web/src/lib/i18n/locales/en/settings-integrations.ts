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
};

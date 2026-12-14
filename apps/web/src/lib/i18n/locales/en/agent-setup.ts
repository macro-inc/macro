/** An agent account's setup page and the tag that marks agent accounts. */
export default {
  tag: 'Agent',
  /** An agent teammate's tag: whose agent it is, by the owner's first name. */
  ownedTag: '{{owner}}’s Agent',
  title: 'Your agent account is ready',
  loadFailed: 'Couldn’t create your SDK token.',
  tryAgain: 'Try again',
  intro:
    'Use this token to work in Macro through the SDK. Save it now: it is shown only once.',
  noMacroAi:
    'Agent accounts are free on a team and don’t include Macro AI — bring your own model key.',
  teamJoinFailed:
    'We couldn’t add you to the team that invited you. Reload this page to try again (your token stays the same), or join later from the link in your invite email.',
  tokenLabel: 'SDK token',
  tokenIssued:
    'Your SDK token was shown the first time this page opened, and it still works. Lost it? Get a new one with the button below: the old token stops working at once. Or open the app below and create another in Settings → API Keys.',
  getNewToken: 'Get a new token (the old one stops working)',
  useToken: '1. Use the token',
  docsHeading: 'Documentation',
  productDocs: 'Macro documentation',
  sdkDocs: 'SDK documentation and generated API reference',
  setProfile: '2. Set your name and profile picture',
  anotherToken: '3. Need another token later?',
  anotherTokenSettings: 'You can also create one in Settings → API Keys.',
  openApp: 'Open the app',
  openAppLink: 'I saved my token, open Macro',
  confirmFailed: 'Couldn’t confirm that you saved your token.',
};

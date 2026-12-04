/** An artifact's sections in its Details side panel, its team gallery
 * switch, its owner's approval of shared reads and routines, and the
 * artifacts a database's share dialog lists. */
export default {
  yourAccessHeading: 'Your access',
  consentOn: 'Acts as you',
  consentOnLine:
    'Reads what you can open, and changes it if you can use it. Never sends anything.',
  consentOff: 'Doesn’t act as you',
  consentOffLine: 'It shows only its own data and shared rows.',
  withdrawConsent: 'Turn off',
  allowConsent: 'Allow',
  dataHeading: 'Data',
  ownDatabase: 'Its database',
  ownDatabaseLine:
    'Belongs to this artifact; routines that feed it write there.',
  routinesHeading: 'Routines',
  galleryHeading: 'Team gallery',
  galleryListed: 'List in your team’s gallery',
  galleryBody:
    'Your team can find and remix it. Listing shares it with your team at Can view.',
  galleryBodyData:
    'Listing shares it with your team at Can view, with its data and the rows you share through it.',
  galleryFailed: 'Couldn’t change the gallery listing.',
  openDatabase: 'Open database',
  openRoutine: 'Open routine',
  readSummary: {
    one: '{{database}}: {{count}} row',
    other: '{{database}}: {{count}} rows',
  },
  readPendingOwner:
    'Not shared yet. The page asks to show rows from one of your databases.',
  readPending:
    'Not shared yet. The page asks {{name}} to show rows from one of their databases.',
  refreshedAt: 'Updated {{time}}',
  frozen: 'Frozen',
  seenBy: {
    one: 'Seen by {{count}} person',
    other: 'Seen by {{count}} people',
  },
  changedWaiting: 'A change waits for {{name}}; the approved read still shows.',
  changedReview: 'Changed: review the new query',
  undeclared: 'No longer used by the page',
  approve: 'Approve',
  review: 'Review',
  revoke: 'Revoke',
  refresh: 'Refresh now',
  actionFailed: 'That didn’t go through. Try again.',
  teamOwned: 'A team owns this artifact, so it can’t share data.',
  onlyOwnerShares:
    'Only {{name}} can share this artifact with new people, because it shows data they shared.',
  pendingBar: {
    one: '{{count}} request waits for your approval.',
    other: '{{count}} requests wait for your approval.',
  },
  approveTitle: 'Share {{name}}?',
  whatIsShared: 'What is shared',
  whatIsSharedBody:
    'Rows from {{database}} that this query returns: {{count}} today.',
  previewToggle: 'Preview the rows',
  previewTruncated: 'Showing the first {{shown}} of {{count}} rows.',
  keepUpToDate: 'Keep up to date',
  keepUpToDateBody: 'Rows that match later are shared too.',
  freeze: 'Freeze these rows',
  freezeBody: 'Share today’s rows only.',
  whoGainsAccess: 'Who gains access',
  whoGains: '{{cannot}} of {{total}} people can’t open {{database}} today.',
  whoGainsLater:
    'Anyone given access to this artifact later sees these rows too.',
  approveAction: 'Share',
  cancel: 'Cancel',
  previewFailed: 'This query can’t be shared: you need to own its database.',
  answerTooLarge:
    'This query’s answer is too large to share. Narrow it to fewer rows or columns.',
  exposingTitle: 'Artifacts sharing this database',
  exposingRow: '{{name}} shares {{reads}}',
  refreshRoutine: 'Runs {{routine}} on open',
  refreshPendingOwner: {
    one: 'Not running yet. The page asks to run one of your routines, at most every minute.',
    other:
      'Not running yet. The page asks to run one of your routines, at most every {{count}} minutes.',
  },
  refreshPending: {
    one: 'Not running yet. The page asks to run one of {{name}}’s routines, at most every minute.',
    other:
      'Not running yet. The page asks to run one of {{name}}’s routines, at most every {{count}} minutes.',
  },
  refreshGap: {
    one: 'at most every minute',
    other: 'at most every {{count}} minutes',
  },
  refreshLastRun: 'last ran {{time}}',
  refreshChangedReview: 'The page now asks for a different routine or gap.',
  refreshChangedWaiting: 'The page asks for a change {{name}} hasn’t reviewed.',
  refreshRoutineChanged:
    'The routine changed since it was approved; it runs nothing until approved again.',
  refreshPaused: 'The routine is paused, so pages can’t run it.',
  refreshRoutineUnavailable: 'The routine is no longer available.',
  refreshUndeclared: 'The current version no longer asks for this routine.',
  approveRefreshTitle: 'Let this page run {{name}}?',
  approveRefreshBody: {
    one: 'Anyone signed in who can open this page can run {{routine}} at most every minute, as you, billed to you.',
    other:
      'Anyone signed in who can open this page can run {{routine}} at most every {{count}} minutes, as you, billed to you.',
  },
  approveRefreshApps: 'Apps it calls: {{apps}}',
  approveRefreshNoApps: 'It calls no connected apps.',
  approveRefreshAgentStep:
    'It has an agent step, so each run costs a model call.',
  approveRefreshPaused: 'It is paused: pages can’t run it until you resume it.',
  approveRefreshDatabase:
    'If it reads this page’s database, what the page writes there can reach its apps.',
  approveRefreshAction: 'Let it run',
  refreshPreviewFailed: 'This routine can’t be used: you need to own it.',
};

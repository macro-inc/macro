/** An artifact's Access tab, its owner's approval of shared reads, and the
 * artifacts a database's share dialog lists. */
export default {
  tab: 'Access',
  usesYourAccess: 'Uses your access',
  appsTitle: 'Apps it uses as you',
  appsBody:
    'The page calls these apps in your own account. Macro asks you before each change it makes in them.',
  appConnected: 'Connected',
  connectApp: 'Connect',
  usesYourAccessBody:
    'This page reads Macro data as you, and if you can use it, changes it as you. It never sends anything for you.',
  withdrawConsent: 'Stop letting it act as me',
  allowConsent: 'Let it act as me',
  ownData: 'Its own data',
  galleryHeading: 'Team gallery',
  galleryListed: 'List in your team’s gallery',
  galleryBody:
    'Your team can find this artifact in the gallery and remix it into their own. Listing shares it with your team at Can view.',
  galleryBodyData:
    'Listing shares it with your team at Can view, so everyone on your team also sees its own data and the reads you share through it.',
  galleryNoTeam:
    'A team gallery is shared within a team, and you’re not on one. To show this artifact to someone, share it with them.',
  galleryFailed: 'Couldn’t change the gallery listing.',
  ownDataNone: 'This artifact keeps no data of its own.',
  openOwnDatabase: 'Open its database',
  sharedDataHeading: 'Data this page shares',
  sharedDataOwnerBody:
    'Everyone who can open this page sees these rows, even if they can’t open the database they come from.',
  sharedDataBody:
    '{{name}} shares these rows with everyone who can open this page.',
  noSharedReads: 'This artifact shares no data.',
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
    one: '{{count}} shared read waits for your approval.',
    other: '{{count}} shared reads wait for your approval.',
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
  refreshesHeading: 'Routines this page runs',
  refreshesOwnerBody:
    'When someone opens the page, it can run one of your routines to fetch fresh data. Runs use your access and are billed to you.',
  refreshesBody:
    'When someone opens the page, it can run one of {{name}}’s routines to fetch fresh data, with their access.',
  refreshRoutine: 'Runs {{routine}} when the page opens',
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

/** An artifact's Access tab, its owner's approval of shared reads, and the
 * artifacts a database's share dialog lists. */
export default {
  tab: 'Access',
  usesYourAccess: 'Uses your access',
  usesYourAccessBody:
    'This page reads Macro data as you, and if you can use it, changes it as you. It never sends anything for you.',
  withdrawConsent: 'Stop letting it act as me',
  allowConsent: 'Let it act as me',
  ownData: 'Its own data',
  ownDataNone: 'This artifact keeps no data of its own.',
  openOwnDatabase: 'Open its database',
  sharedBy: 'Shared by {{name}}',
  sharedByTeam: 'Shared reads',
  noSharedReads: 'This artifact shares no data.',
  readSummary: {
    one: '{{database}}: {{count}} row',
    other: '{{database}}: {{count}} rows',
  },
  readPending: '{{name}} waits for approval',
  refreshedAt: 'Updated {{time}}',
  frozen: 'Frozen',
  seenBy: {
    one: 'Seen by {{count}} person',
    other: 'Seen by {{count}} people',
  },
  waitingFor: 'Waiting for {{name}}',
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
};

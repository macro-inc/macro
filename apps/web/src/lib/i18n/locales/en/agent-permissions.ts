/**
 * Agent permissions in Settings → Agents and the new-agent form: a default
 * per action (read, write, send, delete) and exceptions by SDK entity.
 */
export default {
  permissions: 'Permissions',
  showPermissions: 'Show {{name}}’s permissions',
  hidePermissions: 'Hide {{name}}’s permissions',
  toolPermissions: 'Tool permissions',
  toolPermissionsDescription:
    'Choose a default for each action. Add exceptions by entity.',
  ownDescription: 'Set defaults for this agent and add exceptions by entity.',
  columnAction: 'Action',
  columnDefault: 'Default permission',
  kindRead: 'Read',
  kindWrite: 'Write',
  kindSend: 'Send',
  kindDelete: 'Delete',
  stateAllow: 'Allow',
  stateAsk: 'Ask',
  stateDeny: 'Deny',
  useDefault: 'Use default ({{state}})',
  choosePermission: 'Choose permission',
  exceptionCount: { one: '{{count}} exception', other: '{{count}} exceptions' },
  exceptionsTitle: '{{kind}} exceptions',
  addException: 'Add exception',
  searchEntities: 'Search entities',
  noEntityMatches: 'No entities match',
  othersFollowDefault: {
    one: 'The other entity follows the {{kind}} default.',
    other: 'The other {{count}} entities follow the {{kind}} default.',
  },
  allExcepted: 'Every entity has its own {{kind}} setting.',
  noEntities: 'No entities have {{kind}} actions.',
  defaultLabel: '{{kind}} default permission',
  exceptionLabel: '{{entity}}: {{kind}} permission',
  methodException: '{{entity}} · {{method}}',
  useAnother: 'Use another agent’s permissions',
  setOwn: 'Set my own permissions',
  permissionSource: 'Where this agent’s permissions come from',
  followsNote:
    'This agent automatically follows permission changes made to <h>@{{tag}}</h>.',
  pickAgentNote: 'Pick an agent whose permissions this agent follows.',
  useSameAs: 'Use same permissions as',
  setAgent: 'Set agent',
  chooseAgent: 'Choose an agent',
  sharedWith: {
    one: 'Changes here also apply to {{agents}}, which uses these permissions.',
    other:
      'Changes here also apply to {{agents}}, which use these permissions.',
  },
  backToConversation: 'Back to conversation',
  loading: 'Loading permissions…',
  loadFailed: 'Couldn’t load these permissions.',
  retry: 'Retry',
  saveFailed: 'Couldn’t save the permission change',
  needsPerson: 'Only you can change these permissions, from your own session.',
  unknownTarget: 'That entity is no longer in the SDK. Refresh and try again.',
  chooseFailed: 'Couldn’t change where this agent’s permissions come from',
  newAgentSaveFailed:
    'The agent was created, but its permissions couldn’t be saved. Set them from its Permissions button.',
};

import { AGENT, AGENT_NAME } from './data';

export * from '../../../../lib/core/user/displayName';

export function getDisplayName(id: string | undefined | null) {
  return id === AGENT ? AGENT_NAME : 'Wolf';
}

// The fixture's teammate is the one agent account: the owner rule reads it.
export function isAgentAccount(id: string | undefined | null) {
  return id === AGENT;
}

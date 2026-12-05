import { Team } from '../../entities/teams/team';
import type { MacroClient } from '../../utils/client';
import type { MacroEvent } from '../types';

export type CredentialChangedEvent = Extract<
  MacroEvent,
  { event_type: 'passwords.credential.changed' }
>;

/**
 * Attach the team handle to an agent's credential-change hint. The vault
 * sends it only to the agent that may use the item, so only an agent's own
 * runtime ever receives it: it drops any cached value and fetches anew.
 */
export function hydrateCredentialChangedEvent(
  client: MacroClient,
  { metadata }: CredentialChangedEvent,
) {
  return {
    event_type: 'passwords.credential.changed' as const,
    metadata,
    team: Team.byId(client, metadata.teamId),
  };
}

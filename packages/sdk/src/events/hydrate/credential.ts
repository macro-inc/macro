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

export type CredentialRequestAnsweredEvent = Extract<
  MacroEvent,
  { event_type: 'passwords.credential_request.answered' }
>;

/**
 * Attach the team handle to the hint that a person answered or declined an
 * agent's credential request. Sent only to the asking agent; it is a hint,
 * so read the request's state before acting on it.
 */
export function hydrateCredentialRequestAnsweredEvent(
  client: MacroClient,
  { metadata }: CredentialRequestAnsweredEvent,
) {
  return {
    event_type: 'passwords.credential_request.answered' as const,
    metadata,
    team: Team.byId(client, metadata.teamId),
  };
}

export type AccessRequestResolvedEvent = Extract<
  MacroEvent,
  { event_type: 'passwords.access_request.resolved' }
>;

/**
 * Attach the team handle to the hint that an owner or reviewer resolved an
 * agent's vault access request. Sent only to the asking agent; it is a hint,
 * so read the request's state before acting on it.
 */
export function hydrateAccessRequestResolvedEvent(
  client: MacroClient,
  { metadata }: AccessRequestResolvedEvent,
) {
  return {
    event_type: 'passwords.access_request.resolved' as const,
    metadata,
    team: Team.byId(client, metadata.teamId),
  };
}

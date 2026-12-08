import type { TeamAgent } from '@service-auth/team-agents';
import type { AddRefusal } from '../../settings/core/team-agent-add';

/**
 * Where Add agent is on the Confirm step. Add only asks the server to add
 * the agent, so it ends either in the agent's DM or in one of these
 * refusals, which keep the name:
 * - `no_room`: no computer can be set up right now; nothing was charged.
 * - `refused`: any other refusal, by reason.
 * - `no_computer`: no computer is on sale, so Add has nothing to buy.
 * - `added`: the agent was added but its DM didn't open; Add agent opens it
 *   again, never adding a second agent.
 */
export type AddState =
  | { kind: 'editing' }
  | { kind: 'adding' }
  | { kind: 'no_room' }
  | { kind: 'no_computer' }
  | { kind: 'added'; agent: TeamAgent }
  | { kind: 'refused'; reason: AddRefusal };

/**
 * Whether the creator can be dismissed right now: blocked only while an Add
 * request is in flight, so errors or post-add failures never strand the user.
 */
export function canDismissAgentCreator(addState: AddState): boolean {
  return addState.kind !== 'adding';
}

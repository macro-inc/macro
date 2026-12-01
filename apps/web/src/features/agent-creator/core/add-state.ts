import type { TeamAgent } from '@service-auth/team-agents';
import type { AddRefusal } from '../../settings/core/team-agent-add';

/**
 * Where Add agent is on the Confirm step. Add only asks the server to add
 * the agent (its card is charged after the answer), so it ends either in the
 * agent's DM or in one of these refusals, which keep the name:
 * - `declined`: the card was refused before anything was kept; nothing was
 *   charged. A card refused after the answer shows in the agent's DM.
 * - `no_room`: no computer can be set up right now; nothing was charged.
 * - `refused`: any other refusal, by reason.
 * - `no_computer`: no computer is on sale, so Add has nothing to buy.
 * - `added`: the agent was added but its DM didn't open; Add agent opens it
 *   again, never adding a second agent.
 */
export type AddState =
  | { kind: 'editing' }
  | { kind: 'adding' }
  | { kind: 'declined' }
  | { kind: 'no_room' }
  | { kind: 'no_computer' }
  | { kind: 'added'; agent: TeamAgent }
  | { kind: 'refused'; reason: AddRefusal };

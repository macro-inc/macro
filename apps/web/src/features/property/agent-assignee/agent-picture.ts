import {
  type FirstPartyBotMark,
  firstPartyBotMark,
} from '@core/component/firstPartyBotMark';
import { agentInitial } from '@core/user/agent-initial';

/**
 * How an agent is pictured beside its name: Macro's and partners' own marks,
 * else its photo, else its initial in the avatar a person without a photo
 * gets. Never a stock icon.
 */
export type AgentPicture =
  | { kind: 'mark'; mark: FirstPartyBotMark }
  /** The initial shows if the photo fails to load. */
  | { kind: 'photo'; url: string; initial: string }
  | { kind: 'initial'; initial: string };

/**
 * `name` is undefined while the agent's profile loads: the initial is then
 * empty, a blank avatar rather than a letter that changes once it arrives.
 */
export function agentPicture(agent: {
  id: string;
  name: string | undefined;
  photoUrl?: string;
}): AgentPicture {
  const mark = firstPartyBotMark(agent.id);
  if (mark) return { kind: 'mark', mark };
  const initial = agent.name === undefined ? '' : agentInitial(agent.name);
  if (agent.photoUrl) return { kind: 'photo', url: agent.photoUrl, initial };
  return { kind: 'initial', initial };
}

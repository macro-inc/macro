import { currentModelId } from '@core/component/AI/constant/model';
import type { AgentsMode } from './mode';
import type { RosterAgent } from './roster';

/** A saved default: an agent persona, and a model from its catalog or its own default. */
export type ConversationDefault = { agentId: string; model?: string };

/** The user's saved defaults; a mode without one keeps the composer's own choice. */
export type ConversationDefaults = Partial<
  Record<AgentsMode, ConversationDefault>
>;

/**
 * A default as stored. A model since retired reads as its replacement, the
 * same way saved chats and drafts reopen ({@link currentModelId}).
 */
export function savedConversationDefault(
  agentId: string,
  model: string | null | undefined
): ConversationDefault {
  return { agentId, model: model ? currentModelId(model) : undefined };
}

/** Why a saved default can't start exactly as saved. */
export type ConversationDefaultProblem =
  | { kind: 'agent-missing' }
  | { kind: 'agent-unavailable'; agent: RosterAgent }
  | {
      kind: 'model-unavailable';
      agent: RosterAgent;
      model: string;
      /** The model is on a paid plan the user doesn't have. */
      needsPlan: boolean;
    };

/** A saved default checked against what the user can start now. */
export type ResolvedConversationDefault = {
  saved: ConversationDefault;
  /** The agent to start, absent when the saved one can't start. */
  agent?: RosterAgent;
  /** The model to start it on; absent follows the agent's own default. */
  model?: string;
  problem?: ConversationDefaultProblem;
};

/**
 * Checks a saved default against the mode's agents and the saved agent's
 * model catalog. While the roster settles, an agent not yet listed or not yet
 * known to be reachable is not a problem: availability can still arrive. Only
 * a complete catalog can retire the saved model.
 */
export function resolveConversationDefault(input: {
  saved: ConversationDefault | undefined;
  agents: readonly RosterAgent[];
  settling: boolean;
  catalog: { available: boolean; models: readonly { id: string }[] };
  paidModels: readonly string[];
  hasPaidAccess: boolean;
}): ResolvedConversationDefault | undefined {
  const saved = input.saved;
  if (!saved) return;

  const agent = input.agents.find((option) => option.id === saved.agentId);
  if (!agent) {
    if (input.settling) return { saved };
    return { saved, problem: { kind: 'agent-missing' } };
  }

  if (agent.unavailableReason && !input.settling) {
    return { saved, problem: { kind: 'agent-unavailable', agent } };
  }

  const model = saved.model;
  const retired =
    model !== undefined &&
    input.catalog.available &&
    !input.catalog.models.some((option) => option.id === model);
  if (model !== undefined && retired) {
    return {
      saved,
      agent,
      problem: {
        kind: 'model-unavailable',
        agent,
        model,
        needsPlan: !input.hasPaidAccess && input.paidModels.includes(model),
      },
    };
  }

  return { saved, agent, model };
}

/** Whether the composer's agent and model are exactly the saved default. */
export function isOnDefault(
  saved: ConversationDefault,
  current: { agentId: string | undefined; model: string | undefined },
  agentDefaultModel: string | undefined
): boolean {
  if (current.agentId !== saved.agentId) return false;
  return (saved.model ?? agentDefaultModel) === current.model;
}

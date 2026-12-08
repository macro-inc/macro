import { currentModelId } from '@core/component/AI/constant/model';
import {
  type ChannelModelOption,
  channelOf,
  channelRef,
  isChannelRef,
  parseSelection,
  resolveSelection,
  selectionChannel,
  upgradeLegacySelection,
} from '@core/component/AI/constant/model-channels';
import { catalogModelLabel } from '@core/component/AI/constant/model-label';
import type { AgentsMode } from './mode';
import type { RosterAgent } from './roster';

/**
 * A saved default: an agent persona, and the model choice it starts on, or
 * none to follow the agent's own default. The model is a release channel
 * (`channel:<id>`, resolved to the channel's newest model when a conversation
 * starts) for any model in a channel; only a model outside every channel is
 * saved as its id.
 */
export type ConversationDefault = { agentId: string; model?: string };

/** The user's saved defaults; a mode without one keeps the composer's own choice. */
export type ConversationDefaults = Partial<
  Record<AgentsMode, ConversationDefault>
>;

/**
 * A default as stored. A model id saved before defaults followed channels
 * reads as its channel; one since retired first reads as its replacement, the
 * same way saved chats and drafts reopen ({@link currentModelId}).
 */
export function savedConversationDefault(
  agentId: string,
  model: string | null | undefined
): ConversationDefault {
  if (!model) return { agentId };
  return {
    agentId,
    model: isChannelRef(model)
      ? model
      : upgradeLegacySelection(currentModelId(model)),
  };
}

/**
 * The model choice to save for a pick: the channel of any model in one, so
 * the default follows the channel's newest release, else the model itself.
 * `catalog` names the model when its id alone doesn't say its line.
 */
export function defaultModelChoice(
  model: string,
  catalog: readonly ChannelModelOption[]
): string {
  if (isChannelRef(model)) return model;
  const option = catalog.find((candidate) => candidate.id === model) ?? {
    id: model,
  };
  const membership = channelOf(option);
  return membership ? channelRef(membership.channel.id) : model;
}

/** A default's model choice as a name: a channel by the model it runs on now. */
export function defaultModelLabel(
  model: string,
  catalog: readonly {
    id: string;
    name?: string;
    description?: string | null;
  }[]
): string {
  const resolved = resolveSelection(model, catalog);
  if (resolved) return catalogModelLabel(resolved, catalog);
  const parsed = parseSelection(model);
  if (parsed?.kind !== 'channel') return catalogModelLabel(model, catalog);
  const keyword = parsed.channel.keyword;
  return keyword.charAt(0).toUpperCase() + keyword.slice(1);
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

  // A channel is offered while the catalog has a member of it; it starts on
  // that member, the newest, when the conversation is created.
  const model = saved.model;
  const offered =
    model !== undefined &&
    input.catalog.models.some(
      (option) => option.id === resolveSelection(model, input.catalog.models)
    );
  if (model !== undefined && input.catalog.available && !offered) {
    return {
      saved,
      agent,
      problem: {
        kind: 'model-unavailable',
        agent,
        model,
        needsPlan: !input.hasPaidAccess && needsPlan(model, input.paidModels),
      },
    };
  }

  return { saved, agent, model };
}

/** Whether a model choice is only on a plan the user lacks: a paid model, or a channel of paid models. */
function needsPlan(model: string, paidModels: readonly string[]): boolean {
  const channel = selectionChannel(model);
  if (!channel) return paidModels.includes(model);
  return paidModels.some(
    (paid) => channelOf({ id: paid })?.channel.id === channel
  );
}

/**
 * Whether the composer starts exactly where the saved default does: the same
 * agent, on the model the default's choice resolves to in `catalog` now.
 */
export function isOnDefault(
  saved: ConversationDefault,
  current: { agentId: string | undefined; model: string | undefined },
  agentDefaultModel: string | undefined,
  catalog: readonly ChannelModelOption[]
): boolean {
  if (current.agentId !== saved.agentId) return false;
  const model = saved.model ?? agentDefaultModel;
  return resolveSelection(model, catalog) === current.model;
}

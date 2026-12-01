import { type Span, Telemetry } from '@macro-inc/observability';
import type { ComputerSize } from '@service-auth/computers';
import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import { createSignal, onCleanup } from 'solid-js';
import { createStore } from 'solid-js/store';
import { addRefusal } from '../../settings/core/team-agent-add';
import type { AddState } from '../core/add-state';
import { addBlocker, teamAgentRequest } from '../core/agent-draft';
import { type CreatorStep, nextStep, previousStep } from '../core/steps';

/** What the creator needs from the app. */
export type AgentCreatorCapabilities = {
  teamId: string;
  /** The computer Add buys; `undefined` while loading or with none on sale. */
  computer: () => ComputerSize | undefined;
  /** Whether the computer offer has loaded (`computer` is then final). */
  computerKnown: () => boolean;
  /** Adds the agent; rejects with the server's refusal. */
  create: (request: CreateTeamAgent, span: Span) => Promise<TeamAgent>;
  /** Opens the new agent's DM in place of the creator; whether it opened. */
  openAgent: (agent: TeamAgent) => Promise<boolean>;
  /** Opens Billing to update the card. */
  openBilling: () => void;
  /** Where to start: a draft put aside for Update card. */
  initial?: { name: string; step: CreatorStep };
  /** Remember what was typed before leaving for Billing. */
  saveDraft: (draft: { name: string; step: CreatorStep }) => void;
  forgetDraft: () => void;
};

type CreatorState = {
  step: CreatorStep;
  name: string;
  /** Next was pressed with no usable name: the field says why. */
  nameAsked: boolean;
  add: AddState;
};

/**
 * The agent creator's state and actions: the steps, the name, and Add,
 * which asks the server to add the agent and then hands over to its DM.
 * The card is charged after the server answers, so a decline found later
 * shows in the DM; refusals the server gives at once stay here, with the
 * name kept. One purchase key per creator, replaced after a decline.
 */
export function createAgentCreator(capabilities: AgentCreatorCapabilities) {
  const [state, setState] = createStore<CreatorState>({
    step: capabilities.initial?.step ?? 'name',
    name: capabilities.initial?.name ?? '',
    nameAsked: false,
    add: { kind: 'editing' },
  });
  const [purchaseKey, setPurchaseKey] = createSignal(crypto.randomUUID());
  let disposed = false;
  // Update card puts the draft aside for the next creator; any other way out
  // forgets it.
  let leftForBilling = false;
  onCleanup(() => {
    disposed = true;
    if (!leftForBilling) capabilities.forgetDraft();
  });

  const draft = () => ({
    name: state.name,
    size: capabilities.computer(),
    purchaseKey: purchaseKey(),
  });
  const nameProblem = () => {
    const blocker = addBlocker(draft());
    return blocker === 'name' || blocker === 'name_too_long'
      ? blocker
      : undefined;
  };

  const setName = (name: string) => {
    setState('name', name);
    if (state.nameAsked && !nameProblem()) setState('nameAsked', false);
  };

  /** Moves on, unless the name needs fixing; `false` when it does. */
  const next = (): boolean => {
    if (nameProblem()) {
      setState('nameAsked', true);
      return false;
    }
    const following = nextStep(state.step);
    if (following) setState('step', following);
    return true;
  };

  const back = () => {
    if (state.add.kind === 'adding') return;
    const before = previousStep(state.step);
    if (before) setState({ step: before, add: { kind: 'editing' } });
  };

  const refuse = (span: Span, error: unknown) => {
    const refusal = addRefusal(error);
    span.setAttr('add.outcome', refusal.kind);
    if (refusal.kind === 'refused') {
      span.setAttr('add.refusal', refusal.reason);
      span.error(error);
    }
    span.setAttr('add.observed', !disposed);
    if (disposed) return;
    if (refusal.kind === 'declined') setPurchaseKey(crypto.randomUUID());
    setState('add', refusal);
  };

  /** Opens the agent's DM; on failure Add agent offers it again. */
  const openAdded = async (agent: TeamAgent) => {
    setState('add', { kind: 'adding' });
    const opened = await capabilities.openAgent(agent);
    if (!opened && !disposed) setState('add', { kind: 'added', agent });
    return opened;
  };

  const add = async () => {
    const current = state.add;
    if (current.kind === 'adding') return;
    if (current.kind === 'added') {
      await openAdded(current.agent);
      return;
    }
    if (nameProblem()) {
      setState({ step: 'name', nameAsked: true });
      return;
    }
    const request = teamAgentRequest(draft());
    if (!request) {
      if (capabilities.computerKnown())
        setState('add', { kind: 'no_computer' });
      return;
    }
    setState('add', { kind: 'adding' });
    await Telemetry.span('team-agent.add', async (span) => {
      span.setAttr('team.id', capabilities.teamId);
      span.setAttr('computer.size', request.size);
      let agent: TeamAgent;
      try {
        agent = await capabilities.create(request, span);
      } catch (error) {
        refuse(span, error);
        return;
      }
      if (agent.computerId) span.setAttr('computer.id', agent.computerId);
      span.setAttr('add.outcome', 'added');
      span.setAttr('add.observed', !disposed);
      capabilities.forgetDraft();
      // The DM shows the agent being set up, and its hello once it is up.
      if (disposed) return;
      span.setAttr('add.dm_opened', await openAdded(agent));
    });
  };

  const updateCard = () => {
    leftForBilling = true;
    capabilities.saveDraft({ name: state.name, step: state.step });
    capabilities.openBilling();
  };

  const busy = () => state.add.kind === 'adding';

  return {
    state,
    nameProblem,
    busy,
    setName,
    next,
    back,
    add,
    updateCard,
  };
}

export type AgentCreator = ReturnType<typeof createAgentCreator>;

import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import { createSignal, onCleanup } from 'solid-js';
import { createStore } from 'solid-js/store';
import { addRefusal } from '../../settings/core/team-agent-add';
import type { AddState } from '../core/add-state';
import { addBlocker, teamAgentRequest } from '../core/agent-draft';
import { randomLook } from '../core/agent-portrait';
import type { AgentFace } from '../core/character';
import { type CreatorStep, nextStep, previousStep } from '../core/steps';

/** What the creator needs from the app. */
export type AgentCreatorCapabilities = {
  teamId: string;
  /** The computer has loaded and is not sold out. */
  computerOnSale: () => boolean;
  /** Whether the computer offer has loaded (`computerOnSale` is then final). */
  computerKnown: () => boolean;
  /** What a reopened creator starts from; empty otherwise. */
  initial?: {
    name: string;
    face: AgentFace;
    role: string;
    personality: string;
  };
  /**
   * The address of the agent's picture: an uploaded one as it is, a
   * generated portrait once stored as an image. Rejects when storing it
   * failed.
   */
  storeFace: (face: AgentFace, span: Span) => Promise<string>;
  /** Adds the agent; rejects with the server's refusal. */
  create: (request: CreateTeamAgent, span: Span) => Promise<TeamAgent>;
  /** Opens the new agent's DM in place of the creator; whether it opened. */
  openAgent: (agent: TeamAgent) => Promise<boolean>;
};

type CreatorState = {
  step: CreatorStep;
  name: string;
  /** Next was pressed with no usable name: the field says why. */
  nameAsked: boolean;
  face: AgentFace;
  role: string;
  personality: string;
  /** The face as the agent's picture: stored when leaving the Face step. */
  faceStore: FaceStore;
  add: AddState;
};

/**
 * Where storing the face as the agent's picture is: not yet, under way,
 * done (`url` is `null` when the admin chose to go on without a picture),
 * or failed, which the Face step says, with Retry.
 */
export type FaceStore =
  | { kind: 'none' }
  | { kind: 'storing' }
  | { kind: 'stored'; url: string | null }
  | { kind: 'failed' };

/**
 * The agent creator's state and actions: the steps, the name, and Add,
 * which asks the server to add the agent and then hands over to its DM.
 * Refusals the server gives stay here, with the name kept. One purchase key
 * per creator, replaced after a decline.
 */
export function createAgentCreator(capabilities: AgentCreatorCapabilities) {
  const [state, setState] = createStore<CreatorState>({
    step: 'name',
    name: capabilities.initial?.name ?? '',
    nameAsked: false,
    face: capabilities.initial?.face ?? {
      kind: 'portrait',
      look: randomLook(),
    },
    role: capabilities.initial?.role ?? '',
    personality: capabilities.initial?.personality ?? '',
    faceStore: { kind: 'none' },
    add: { kind: 'editing' },
  });
  const [purchaseKey, setPurchaseKey] = createSignal(crypto.randomUUID());
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const draft = () => ({
    name: state.name,
    // Set as Add stores the face; nothing to check before.
    avatarUrl: null,
    role: state.role,
    personality: state.personality,
    computerOnSale: capabilities.computerOnSale(),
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

  // A changed face is stored again when leaving the Face step.
  const setFace = (face: AgentFace) =>
    setState({ face, faceStore: { kind: 'none' } });

  const storeFace = () =>
    Telemetry.span('team-agent.store_face', async (span) => {
      const face = state.face;
      span.setAttr('agent.face', face.kind);
      setState('faceStore', { kind: 'storing' });
      let url: string;
      try {
        url = await capabilities.storeFace(face, span);
      } catch (error) {
        span.error(error);
        if (!disposed && state.face === face)
          setState('faceStore', { kind: 'failed' });
        return;
      }
      // A face changed meanwhile is stored when the step is left again.
      if (disposed || state.face !== face) return;
      setState({ faceStore: { kind: 'stored', url }, step: 'role' });
    });

  /** After a failed store, goes on with the agent's initials instead. */
  const continueWithoutPicture = () =>
    setState({ faceStore: { kind: 'stored', url: null }, step: 'role' });
  const setRole = (role: string) => setState('role', role);
  const setPersonality = (personality: string) =>
    setState('personality', personality);

  /**
   * Moves on, unless the name needs fixing; `false` when it does. Leaving
   * the Face step stores the face first, and moves on once it is stored.
   */
  const next = (): boolean => {
    if (nameProblem()) {
      setState('nameAsked', true);
      return false;
    }
    if (state.step === 'face' && state.faceStore.kind !== 'stored') {
      if (state.faceStore.kind !== 'storing')
        fireAndForget(storeFace(), 'agent-creator.face');
      return true;
    }
    const following = nextStep(state.step);
    if (following) setState('step', following);
    return true;
  };

  /** Once added, the agent keeps its name: Add agent only opens its DM. */
  const canGoBack = () =>
    state.add.kind !== 'adding' && state.add.kind !== 'added';

  const back = () => {
    if (!canGoBack()) return;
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
      // Which character steps were filled, never what they say.
      span.setAttr('agent.face', state.face.kind);
      span.setAttr('agent.has_role', request.jobDescription !== '');
      span.setAttr('agent.has_personality', request.personality !== '');
      const avatarUrl =
        state.faceStore.kind === 'stored' ? state.faceStore.url : null;
      span.setAttr('agent.has_avatar', avatarUrl !== null);
      let agent: TeamAgent;
      try {
        agent = await capabilities.create({ ...request, avatarUrl }, span);
      } catch (error) {
        refuse(span, error);
        return;
      }
      if (agent.computerId) span.setAttr('computer.id', agent.computerId);
      span.setAttr('add.outcome', 'added');
      span.setAttr('add.observed', !disposed);
      // The DM shows the agent being set up, and its hello once it is up.
      if (disposed) return;
      span.setAttr('add.dm_opened', await openAdded(agent));
    });
  };

  const busy = () =>
    state.add.kind === 'adding' || state.faceStore.kind === 'storing';

  return {
    state,
    nameProblem,
    busy,
    canGoBack,
    setName,
    setFace,
    setRole,
    setPersonality,
    next,
    continueWithoutPicture,
    back,
    add,
  };
}

export type AgentCreator = ReturnType<typeof createAgentCreator>;

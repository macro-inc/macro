import { type Span, Telemetry } from '@macro-inc/observability';
import {
  fetchTeamAgents,
  useBuyTeamAgentComputerMutation,
  useCreateTeamAgentMutation,
} from '@queries/team-agents/team-agents';
import { recordAgentTelemetryId } from '@queries/team-agents/telemetry-id';
import type { ComputerSize } from '@service-auth/computers';
import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import { createSignal, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import { waitForProgress } from '../computers/primitives/wait-for-progress';
import {
  ADD_AGENT_WAIT_MS,
  ADD_AGENT_WAITS_FOR,
  type AddAgentEnding,
  type AddAgentState,
  addedAgentProgress,
  addRefusal,
} from '../core/team-agent-add';
import { retryTeamAgentComputer } from './team-agent-status';

/**
 * The agent's progress, or `undefined` when the list couldn't be read. The
 * wait span keeps the last status read, so a timeout shows whether the
 * computer was still being set up or up with the agent starting.
 */
async function readProgress(teamId: string, userId: string, wait: Span) {
  try {
    const agents = await fetchTeamAgents(teamId);
    const status = agents.agents.find((item) => item.userId === userId)?.status;
    wait.setAttr('wait.agent_status', status ?? 'missing');
    return addedAgentProgress(agents.agents, userId);
  } catch {
    return undefined;
  }
}

/**
 * The part of Add under way: its request (the invite, or a retry's start)
 * or the wait for the agent to come online.
 */
type AddPhase = 'idle' | 'request' | 'wait';

/** Where the dialog goes once the agent is online, or is taking longer. */
export type AddedAgent = { agent: TeamAgent; online: boolean };

/**
 * Add an agent teammate and wait in the dialog until it is online. One
 * purchase key per dialog, replaced only once a purchase is undone (a
 * decline, answered by the invite or found during its wait, or a refund
 * after a second failed start), so a retry never pays twice. An agent whose
 * card was declined is kept: from then on Add (and the notice's Try again)
 * buys that agent a computer again instead of inviting another.
 */
export function useAddTeamAgent(options: {
  teamId: () => string;
  /** It is online (`online`), or still starting after the wait. */
  onAdded: (added: AddedAgent) => void;
}) {
  const create = useCreateTeamAgentMutation();
  const buy = useBuyTeamAgentComputerMutation();
  const [state, setState] = createSignal<AddAgentState>({ kind: 'editing' });
  // The agent kept after its card was declined, waiting for a computer.
  let declinedAgent: TeamAgent | undefined;
  const [purchaseKey, setPurchaseKey] = createSignal(crypto.randomUUID());
  let disposed = false;
  let phase: AddPhase = 'idle';
  // Set once the hook is disposed while Add runs (the dialog closed, the
  // page navigated or the panel remounted), so its span says the result was
  // never shown rather than a plain timeout.
  let disposedDuring: Exclude<AddPhase, 'idle'> | undefined;
  onCleanup(() => {
    disposed = true;
    if (phase !== 'idle') disposedDuring = phase;
  });
  const stopped = () => disposed;

  const finish = (
    span: Span,
    ending: AddAgentEnding,
    agent: TeamAgent,
    attempt: number
  ) => {
    span.setAttr('add.waits_for', ADD_AGENT_WAITS_FOR);
    span.setAttr('add.observed', !disposed);
    if (disposed) {
      span.setAttr('add.outcome', 'disposed');
      span.setAttr('add.ending', ending);
      if (disposedDuring) span.setAttr('add.disposed_during', disposedDuring);
      return;
    }
    span.setAttr('add.outcome', ending);
    match(ending)
      .with('online', 'slow', () => {
        declinedAgent = undefined;
        options.onAdded({ agent, online: ending === 'online' });
      })
      // The card was refused after the answer; the agent stays, waiting in
      // its DM, for Try again to buy it a computer.
      .with('declined', () => {
        declinedAgent = agent;
        setPurchaseKey(crypto.randomUUID());
        setState({ kind: 'declined', agent });
      })
      // Taken back. Within the first wait only a declined charge did that,
      // on a server that didn't keep the agent (a refund needs two failed
      // starts, minutes apart); after a retry it is that refund.
      .with('gone', () => {
        declinedAgent = undefined;
        setPurchaseKey(crypto.randomUUID());
        setState(attempt === 1 ? { kind: 'declined' } : { kind: 'refunded' });
      })
      .with('failed', () => {
        // The second failure is undone on the server: charge and computer.
        if (attempt > 1 || !agent.computerId) {
          setPurchaseKey(crypto.randomUUID());
          setState({ kind: 'refunded' });
          return;
        }
        setState({ kind: 'not_started', agent });
      })
      .exhaustive();
  };

  const waitOnline = async (
    span: Span,
    teamId: string,
    agent: TeamAgent,
    attempt: number
  ) => {
    phase = 'wait';
    const ending = await span.span('team-agent.add.wait_online', (wait) =>
      waitForProgress({
        read: () => readProgress(teamId, agent.userId, wait),
        waitMs: ADD_AGENT_WAIT_MS,
        span: wait,
        stopped,
      })
    );
    phase = 'idle';
    finish(span, ending, agent, attempt);
    await recordAgentTelemetryId(span, agent.userId);
  };

  /** A refused request: the dialog says why, with the name and size kept. */
  const refuse = (span: Span, error: unknown, size: ComputerSize) => {
    const refused = addRefusal(error);
    span.setAttr('add.outcome', refused.kind);
    span.setAttr('add.observed', !disposed);
    if (refused.kind === 'refused') span.setAttr('add.refusal', refused.reason);
    if (disposedDuring) span.setAttr('add.disposed_during', disposedDuring);
    phase = 'idle';
    if (disposed) return;
    if (refused.kind === 'declined') setPurchaseKey(crypto.randomUUID());
    setState(
      match(refused)
        .returnType<AddAgentState>()
        .with({ kind: 'declined' }, () => ({
          kind: 'declined',
          agent: declinedAgent,
        }))
        .with({ kind: 'no_room' }, () => ({ kind: 'no_room', size }))
        .otherwise((other) => other)
    );
  };

  /**
   * Buys the declined agent a computer again, with this attempt's purchase
   * key, then waits as Add does. The same agent, never a second invite.
   */
  const buyAgain = async (
    agent: TeamAgent,
    purchaseKey: string,
    size: ComputerSize
  ) => {
    const teamId = options.teamId();
    setState({ kind: 'adding' });
    await Telemetry.span('team-agent.add', async (span) => {
      span.setAttr('team.id', teamId);
      span.setAttr('computer.size', size);
      span.setAttr('add.attempt', 1);
      span.setAttr('add.buy_again', true);
      let bought: TeamAgent;
      phase = 'request';
      try {
        bought = await buy.mutateAsync({
          teamId,
          userId: agent.userId,
          request: { purchaseKey, size },
          parentSpan: span,
        });
      } catch (error) {
        refuse(span, error, size);
        return;
      }
      if (bought.computerId) span.setAttr('computer.id', bought.computerId);
      await waitOnline(span, teamId, bought, 1);
    });
  };

  const add = async (request: CreateTeamAgent, size: ComputerSize) => {
    if (state().kind === 'adding') return;
    if (declinedAgent) {
      await buyAgain(declinedAgent, request.purchaseKey, size);
      return;
    }
    const teamId = options.teamId();
    setState({ kind: 'adding' });
    await Telemetry.span('team-agent.add', async (span) => {
      span.setAttr('team.id', teamId);
      span.setAttr('computer.size', request.size);
      span.setAttr('add.attempt', 1);
      let agent: TeamAgent;
      phase = 'request';
      try {
        agent = await create.mutateAsync({ teamId, request, parentSpan: span });
      } catch (error) {
        refuse(span, error, size);
        return;
      }
      if (agent.computerId) span.setAttr('computer.id', agent.computerId);
      await waitOnline(span, teamId, agent, 1);
    });
  };

  /** Starts the agent's computer again, on the same computer, no new charge. */
  const retry = async (agent: TeamAgent) => {
    const computerId = agent.computerId;
    if (!computerId || state().kind === 'adding') return;
    const teamId = options.teamId();
    setState({ kind: 'adding' });
    await Telemetry.span('team-agent.add', async (span) => {
      span.setAttr('team.id', teamId);
      span.setAttr('computer.id', computerId);
      span.setAttr('add.attempt', 2);
      phase = 'request';
      try {
        await span.span('team-agent.add.retry', () =>
          retryTeamAgentComputer(computerId)
        );
      } catch {
        span.setAttr('add.outcome', 'retry_refused');
        span.setAttr('add.observed', !disposed);
        if (disposedDuring) span.setAttr('add.disposed_during', disposedDuring);
        phase = 'idle';
        if (!disposed) setState({ kind: 'not_started', agent });
        await recordAgentTelemetryId(span, agent.userId);
        return;
      }
      await waitOnline(span, teamId, agent, 2);
    });
  };

  return {
    state,
    purchaseKey,
    /** Back to editing after the name or size changed. */
    edit: () => {
      const current = state().kind;
      if (current === 'no_room' || current === 'refused')
        setState({ kind: 'editing' });
    },
    add,
    retry,
  };
}

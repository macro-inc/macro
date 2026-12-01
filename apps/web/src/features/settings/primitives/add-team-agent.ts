import { type Span, Telemetry } from '@macro-inc/observability';
import {
  fetchTeamAgents,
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
 * decline, or a refund after a second failed start), so a retry never pays
 * twice.
 */
export function useAddTeamAgent(options: {
  teamId: () => string;
  /** It is online (`online`), or still starting after the wait. */
  onAdded: (added: AddedAgent) => void;
}) {
  const create = useCreateTeamAgentMutation();
  const [state, setState] = createSignal<AddAgentState>({ kind: 'editing' });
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
    attempt: number,
    /** On the admin's own machine: nothing was bought, nothing to undo. */
    own = false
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
    if (own) {
      match(ending)
        // Its DM's setup card says where it is, including a failed start
        // on the machine, which the machine retries or the admin fixes.
        .with('online', 'slow', 'failed', () =>
          options.onAdded({ agent, online: ending === 'online' })
        )
        // Removed while it started: there is nothing of it to show.
        .with('gone', () => {
          setPurchaseKey(crypto.randomUUID());
          setState({ kind: 'refused', reason: 'unknown' });
        })
        .exhaustive();
      return;
    }
    match(ending)
      .with('online', 'slow', () =>
        options.onAdded({ agent, online: ending === 'online' })
      )
      // Taken back with its charge undone, e.g. after a second failed start.
      .with('gone', () => {
        setPurchaseKey(crypto.randomUUID());
        setState({ kind: 'refunded' });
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

  const add = async (
    request: CreateTeamAgent,
    size: ComputerSize | undefined
  ) => {
    if (state().kind === 'adding') return;
    const teamId = options.teamId();
    setState({ kind: 'adding' });
    await Telemetry.span('team-agent.add', async (span) => {
      span.setAttr('team.id', teamId);
      if (request.size) span.setAttr('computer.size', request.size);
      span.setAttr('computer.own', !!request.computer);
      span.setAttr('add.attempt', 1);
      let agent: TeamAgent;
      phase = 'request';
      try {
        agent = await create.mutateAsync({ teamId, request, parentSpan: span });
      } catch (error) {
        const refused = addRefusal(error);
        span.setAttr('add.outcome', refused.kind);
        span.setAttr('add.observed', !disposed);
        if (refused.kind === 'refused')
          span.setAttr('add.refusal', refused.reason);
        if (disposedDuring) span.setAttr('add.disposed_during', disposedDuring);
        phase = 'idle';
        if (disposed) return;
        if (refused.kind === 'declined') setPurchaseKey(crypto.randomUUID());
        setState(
          match(refused)
            .returnType<AddAgentState>()
            .with({ kind: 'no_room' }, () =>
              // Only a Macro computer runs out of room.
              size
                ? { kind: 'no_room', size }
                : { kind: 'refused', reason: 'unknown' }
            )
            .otherwise((other) => other)
        );
        return;
      }
      if (agent.computerId) span.setAttr('computer.id', agent.computerId);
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
      finish(span, ending, agent, 1, !!request.computer);
      await recordAgentTelemetryId(span, agent.userId);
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
      finish(span, ending, agent, 2);
      await recordAgentTelemetryId(span, agent.userId);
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

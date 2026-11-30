import { fireAndForget } from '@core/util/fireAndForget';
import { sleep } from '@core/util/sleep';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  fetchTeamAgents,
  inviteInFlight,
  refreshInvitingTeam,
  useCreateTeamAgentMutation,
} from '@queries/team-agents/team-agents';
import { recordAgentTelemetryId } from '@queries/team-agents/telemetry-id';
import type { ComputerSize } from '@service-auth/computers';
import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import { createSignal, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import { waitForProgress } from '../computers/primitives/wait-for-progress';
import {
  ADD_AGENT_POLL_MS,
  ADD_AGENT_SLOW_MS,
  ADD_AGENT_WAIT_MS,
  ADD_AGENT_WAITS_FOR,
  type AddAgentEnding,
  type AddAgentStage,
  type AddAgentState,
  addAgentStage,
  addedAgentProgress,
  addRefusal,
  findCreatedAgent,
  type Refusal,
} from '../core/team-agent-add';
import {
  forgetPendingInvite,
  type PendingAgentInvite,
  readPendingInvite,
  updatePendingInvite,
  writePendingInvite,
} from './pending-agent-invite';
import { retryTeamAgentComputer } from './team-agent-status';

/** How many times a picked-up create reads the team's list before it gives up. */
const FIND_READS = 3;

/**
 * The agent's progress, or `undefined` when the list couldn't be read. The
 * wait span keeps the last status read, so a timeout shows whether the
 * computer was still being set up or up with the agent starting. `seen`
 * hears the agent as listed, for the dialog's stage.
 */
async function readProgress(
  teamId: string,
  userId: string,
  wait: Span,
  seen: (agent: TeamAgent) => void
) {
  try {
    const agents = await fetchTeamAgents(teamId);
    const agent = agents.agents.find((item) => item.userId === userId);
    wait.setAttr('wait.agent_status', agent?.status ?? 'missing');
    if (agent) seen(agent);
    return addedAgentProgress(agents.agents, userId);
  } catch {
    return undefined;
  }
}

/**
 * The agent a create this tab lost track of made: by its user id once the
 * invite answered, else by name and time. `undefined` when it isn't listed;
 * `unreadable` when the list couldn't be read.
 */
async function findInvitedAgent(
  teamId: string,
  invite: PendingAgentInvite
): Promise<TeamAgent | undefined | 'unreadable'> {
  for (let read = 1; read <= FIND_READS; read += 1) {
    try {
      const { agents } = await fetchTeamAgents(teamId);
      if (invite.agentUserId)
        return agents.find((agent) => agent.userId === invite.agentUserId);
      return findCreatedAgent(agents, invite);
    } catch {
      if (read < FIND_READS) await sleep(ADD_AGENT_POLL_MS);
    }
  }
  return 'unreadable';
}

/**
 * The part of Add under way: its request (the invite, or a retry's start)
 * or the wait for the agent to come online.
 */
type AddPhase = 'idle' | 'request' | 'wait';

/** Where the dialog goes once the agent is online, or is taking longer. */
export type AddedAgent = { agent: TeamAgent; online: boolean };

/**
 * Add an agent teammate and show its create's stages in the dialog until it
 * is online. One purchase key per create, replaced only once a purchase is
 * undone (a decline, or a refund after a second failed start), so a retry
 * never pays twice. The create outlives the dialog: closing it, or reloading
 * the page, and opening Invite Agent again picks the same create up
 * (`pending-agent-invite`), without sending it again.
 */
export function useAddTeamAgent(options: {
  teamId: () => string;
  /** It is online (`online`), or still starting and its DM was asked for. */
  onAdded: (added: AddedAgent) => void;
}) {
  const create = useCreateTeamAgentMutation();
  const restored = readPendingInvite(options.teamId());
  const [state, setState] = createSignal<AddAgentState>({ kind: 'editing' });
  const [purchaseKey, setPurchaseKey] = createSignal(
    restored?.purchaseKey ?? crypto.randomUUID()
  );
  let disposed = false;
  let phase: AddPhase = 'idle';
  // Set once the hook is disposed while Add runs (the dialog closed, the
  // page navigated or the panel remounted), so its span says the result was
  // never shown rather than a plain timeout.
  let disposedDuring: Exclude<AddPhase, 'idle'> | undefined;
  let slowTimer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => {
    // Closed on a create under way: Members lists the agent setting up.
    if (state().kind === 'adding')
      fireAndForget(refreshInvitingTeam(options.teamId()), 'team-agent.add');
    disposed = true;
    if (phase !== 'idle') disposedDuring = phase;
    clearTimeout(slowTimer);
  });
  const stopped = () => disposed;

  /** Shows the create under way, `slow` once it is past the usual time. */
  const beginAdding = (stage: AddAgentStage, startedAt: number) => {
    clearTimeout(slowTimer);
    const left = startedAt + ADD_AGENT_SLOW_MS - Date.now();
    setState({ kind: 'adding', stage, slow: left <= 0 });
    if (left <= 0) return;
    slowTimer = setTimeout(() => {
      const current = state();
      if (current.kind === 'adding') setState({ ...current, slow: true });
    }, left);
  };
  const showStage = (stage: AddAgentStage) => {
    const current = state();
    if (current.kind === 'adding' && current.stage !== stage)
      setState({ ...current, stage });
  };
  const settle = (next: AddAgentState) => {
    clearTimeout(slowTimer);
    setState(next);
  };
  const forget = (key: string) => forgetPendingInvite(options.teamId(), key);

  const finish = (
    span: Span,
    ending: AddAgentEnding,
    agent: TeamAgent,
    attempt: number,
    /** Its computer was bought, as last listed. */
    bought: boolean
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
    const key = purchaseKey();
    match(ending)
      .with('online', () => {
        forget(key);
        settle({ kind: 'editing' });
        options.onAdded({ agent, online: true });
      })
      // Still starting after the wait: it carries on, and the dialog says
      // so. Its row in Members follows it from here.
      .with('slow', () => {
        forget(key);
        settle({ kind: 'timed_out', agent });
      })
      .with('gone', 'failed', (end) => {
        forget(key);
        // A create picked up after a reload whose invite died before buying
        // a computer: nothing was charged under its key, and a leftover
        // account would keep that key taken, so the next Add buys afresh.
        if (!bought) {
          setPurchaseKey(crypto.randomUUID());
          settle({ kind: 'unfinished' });
          return;
        }
        // The second failure is undone on the server: charge and computer.
        // So is a start that took the agent back.
        if (end === 'gone' || attempt > 1) {
          setPurchaseKey(crypto.randomUUID());
          settle({ kind: 'refunded' });
          return;
        }
        settle({ kind: 'not_started', agent });
      })
      .exhaustive();
  };

  /** Shows a refused invite, or keeps it for the dialog opened next. */
  const refuse = (span: Span, error: unknown, size: ComputerSize) => {
    const refused: Refusal = addRefusal(error);
    span.setAttr('add.outcome', refused.kind);
    span.setAttr('add.observed', !disposed);
    if (refused.kind === 'refused') span.setAttr('add.refusal', refused.reason);
    if (disposedDuring) span.setAttr('add.disposed_during', disposedDuring);
    phase = 'idle';
    const key = purchaseKey();
    // The first request still owns the create: keep it, and its key, so a
    // later Add never buys under a new one meanwhile.
    const inProgress =
      refused.kind === 'refused' && refused.reason === 'in_progress';
    if (disposed) {
      if (!inProgress)
        updatePendingInvite(options.teamId(), key, { refusal: refused });
      return;
    }
    if (!inProgress) forget(key);
    showRefusal(refused, size);
  };
  const showRefusal = (refused: Refusal, size: ComputerSize) => {
    if (refused.kind === 'declined') setPurchaseKey(crypto.randomUUID());
    settle(
      match(refused)
        .returnType<AddAgentState>()
        .with({ kind: 'no_room' }, () => ({ kind: 'no_room', size }))
        .otherwise((other) => other)
    );
  };

  /** Follows the agent until it is online, failed, or the wait runs out. */
  const watch = async (span: Span, agent: TeamAgent, attempt: number) => {
    const teamId = options.teamId();
    if (agent.computerId) span.setAttr('computer.id', agent.computerId);
    let latest = agent;
    showStage(addAgentStage(agent));
    phase = 'wait';
    const ending = await span.span('team-agent.add.wait_online', (wait) =>
      waitForProgress({
        read: () =>
          readProgress(teamId, agent.userId, wait, (listed) => {
            latest = listed;
            showStage(addAgentStage(listed));
          }),
        waitMs: ADD_AGENT_WAIT_MS,
        pollMs: ADD_AGENT_POLL_MS,
        span: wait,
        stopped,
      })
    );
    phase = 'idle';
    finish(span, ending, agent, attempt, !!latest.computerId);
    await recordAgentTelemetryId(span, agent.userId);
  };

  const add = async (request: CreateTeamAgent, size: ComputerSize) => {
    if (state().kind === 'adding') return;
    const teamId = options.teamId();
    const startedAt = Date.now();
    // The key the request carries is the one its record and refusal follow.
    setPurchaseKey(request.purchaseKey);
    writePendingInvite({
      teamId,
      purchaseKey: request.purchaseKey,
      name: request.name,
      size,
      startedAt,
    });
    beginAdding('purchase', startedAt);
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
      updatePendingInvite(teamId, request.purchaseKey, {
        agentUserId: agent.userId,
      });
      await watch(span, agent, 1);
    });
  };

  /**
   * Picks up the create this tab started and didn't see end: its request if
   * it is still in flight, else the agent it made, read from the team's list.
   * Never sends the invite again; when no agent is listed, Add agent does,
   * with the same purchase key.
   */
  const resume = async (invite: PendingAgentInvite) => {
    if (invite.refusal) {
      forget(invite.purchaseKey);
      showRefusal(invite.refusal, invite.size);
      return;
    }
    beginAdding(invite.agentUserId ? 'computer' : 'purchase', invite.startedAt);
    await Telemetry.span('team-agent.add', async (span) => {
      span.setAttr('team.id', invite.teamId);
      span.setAttr('computer.size', invite.size);
      span.setAttr('add.attempt', 1);
      const inFlight = inviteInFlight(invite.purchaseKey);
      let agent: TeamAgent | undefined | 'unreadable';
      phase = 'request';
      if (inFlight) {
        try {
          agent = await inFlight;
        } catch (error) {
          refuse(span, error, invite.size);
          return;
        }
      } else {
        agent = await findInvitedAgent(invite.teamId, invite);
      }
      phase = 'idle';
      if (agent && agent !== 'unreadable') {
        // Online while no dialog watched: its ready notice already said so,
        // and this dialog starts a new invite.
        if (
          !disposed &&
          addedAgentProgress([agent], agent.userId) === 'online'
        ) {
          span.setAttr('add.outcome', 'online');
          forget(invite.purchaseKey);
          setPurchaseKey(crypto.randomUUID());
          settle({ kind: 'editing' });
          return;
        }
        await watch(span, agent, 1);
        return;
      }
      span.setAttr('add.outcome', 'unfinished');
      if (disposed) return;
      // Bought and then taken back while no dialog watched: undone.
      if (agent === undefined && invite.agentUserId) {
        forget(invite.purchaseKey);
        setPurchaseKey(crypto.randomUUID());
        settle({ kind: 'refunded' });
        return;
      }
      settle({ kind: 'unfinished' });
    });
  };

  /** Starts the agent's computer again, on the same computer, no new charge. */
  const retry = async (agent: TeamAgent) => {
    const computerId = agent.computerId;
    if (!computerId || state().kind === 'adding') return;
    const teamId = options.teamId();
    beginAdding('computer', Date.now());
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
        if (!disposed) settle({ kind: 'not_started', agent });
        await recordAgentTelemetryId(span, agent.userId);
        return;
      }
      await watch(span, agent, 2);
    });
  };

  return {
    state,
    purchaseKey,
    /** The name and size of the create picked up, to start the form from. */
    restored: restored && { name: restored.name, size: restored.size },
    /** Picks up a create this tab started and didn't see end. */
    resume: () => (restored ? resume(restored) : Promise.resolve()),
    /** Back to editing after the name or size changed. */
    edit: () => {
      const current = state().kind;
      if (current === 'no_room' || current === 'refused')
        setState({ kind: 'editing' });
    },
    add,
    retry,
    /** Opens the DM of an agent still starting after the wait. */
    openStarting: (agent: TeamAgent) => {
      forget(purchaseKey());
      options.onAdded({ agent, online: false });
    },
  };
}

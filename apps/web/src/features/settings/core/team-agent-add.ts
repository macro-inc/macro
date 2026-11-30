import { ThrownResultError } from '@core/util/result';
import type { ComputerSize } from '@service-auth/computers';
import type { TeamAgent } from '@service-auth/team-agents';
import { match } from 'ts-pattern';
import { purchaseRefusalOf } from '../computers/core/purchase-refusal';

/**
 * How long Add watches the agent come up in its dialog. Past it, the dialog
 * says the agent is still starting and offers its DM; setup carries on.
 */
export const ADD_AGENT_WAIT_MS = 5 * 60_000;

/**
 * Past this, the dialog says the start is taking longer than usual. A
 * first create has taken about 25 s end to end.
 */
export const ADD_AGENT_SLOW_MS = 60_000;

/** How often Add reads the agent's status while it watches. */
export const ADD_AGENT_POLL_MS = 1_000;

/**
 * Where a create stands, for the dialog's stages: making the account and
 * buying its computer (the invite request), starting the computer, then
 * starting the agent on it. Ready is the agent's own online report.
 */
export type AddAgentStage = 'purchase' | 'computer' | 'agent';

export const ADD_AGENT_STAGES: readonly AddAgentStage[] = [
  'purchase',
  'computer',
  'agent',
];

/**
 * The stage an invited agent is at: no computer bought yet is still the
 * purchase, a computer being set up is its start, and an up computer is
 * waiting on the agent.
 */
export function addAgentStage(
  agent: Pick<TeamAgent, 'status' | 'computerId'> | undefined
): AddAgentStage {
  if (!agent?.computerId) return 'purchase';
  return (
    match(agent.status)
      .returnType<AddAgentStage>()
      .with('provisioning', 'paused', 'failed', 'released', () => 'computer')
      .with('starting', 'unhealthy', 'running', () => 'agent')
      // A status a newer server sends reads as the computer still starting.
      .exhaustive(() => 'computer')
  );
}

/**
 * What ends Add's wait: `online`, the agent reported itself online (its
 * greeting follows in the DM), or `computer_up`, its computer is up and the
 * agent is still starting. A switch for the online-wait experiment: flip to
 * `computer_up` if measurements show waiting for online is too slow.
 */
export type AddAgentWaitsFor = 'online' | 'computer_up';

export const ADD_AGENT_WAITS_FOR: AddAgentWaitsFor = 'online';

/**
 * Where a just-added agent is, for the dialog that waits on it: still
 * coming up, online, its computer failed to start, or gone (taken back with
 * its charge undone).
 */
export type AddedAgentProgress = 'waiting' | 'online' | 'failed' | 'gone';

/**
 * The progress of the agent `userId` names in the team's list. An agent
 * missing from the list, or whose computer was released, was taken back.
 */
export function addedAgentProgress(
  agents: readonly Pick<TeamAgent, 'userId' | 'status'>[],
  userId: string,
  waitsFor: AddAgentWaitsFor = ADD_AGENT_WAITS_FOR
): AddedAgentProgress {
  const agent = agents.find((item) => item.userId === userId);
  if (!agent) return 'gone';
  return (
    match(agent.status)
      .returnType<AddedAgentProgress>()
      .with('provisioning', () => 'waiting')
      .with('starting', () =>
        waitsFor === 'computer_up' ? 'online' : 'waiting'
      )
      .with('running', () => 'online')
      .with('released', () => 'gone')
      // Not answering yet, but coming back by itself.
      .with('unhealthy', () => 'waiting')
      .with('failed', 'paused', () => 'failed')
      // A status a newer server sends keeps waiting, into the slow path.
      .exhaustive(() => 'waiting')
  );
}

/** What the Add dialog ends in once the wait is over. */
export type AddAgentEnding = Exclude<AddedAgentProgress, 'waiting'> | 'slow';

/**
 * The agent a create that this tab lost track of (the page reloaded while it
 * ran) made, read from the team's list: the newest agent with its name made
 * since the create started, allowing for clock skew. `undefined` when none
 * is listed, so the create didn't finish.
 */
export function findCreatedAgent<
  Agent extends Pick<TeamAgent, 'name' | 'createdAt'>,
>(
  agents: readonly Agent[],
  invite: { name: string; startedAt: number }
): Agent | undefined {
  const since = invite.startedAt - CREATE_CLOCK_SKEW_MS;
  return agents
    .filter(
      (agent) =>
        agent.name === invite.name && Date.parse(agent.createdAt) >= since
    )
    .sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt))[0];
}

/** How far the server's clock may be behind this one. */
const CREATE_CLOCK_SKEW_MS = 2 * 60_000;

/**
 * Where the Add dialog is. While `adding` it shows the create's `stage`, and
 * `slow` once it has taken longer than usual; it can be closed and reopened,
 * and picks the same create up again. Every failure keeps the dialog open
 * with the name and size, and says what happened to the money:
 * - `declined`: the card was refused; nothing was bought or kept.
 * - `no_room`: no host has room for `size`; nothing was charged.
 * - `not_started`: the computer or agent failed to start; Add agent starts it
 *   again on the same computer, without a new charge.
 * - `refunded`: it failed again; the charge was undone and the computer
 *   released, so Add agent buys afresh.
 * - `refused`: any other refusal, in the server's words.
 * - `unfinished`: the page reloaded during a create and no agent from it is
 *   listed; Add agent sends it again with the same purchase key, so it is
 *   never bought twice.
 * - `timed_out`: the agent still isn't online after the wait; it keeps
 *   starting, and its DM shows where it is.
 */
export type AddAgentState =
  | { kind: 'editing' }
  | { kind: 'adding'; stage: AddAgentStage; slow: boolean }
  | { kind: 'unfinished' }
  | { kind: 'timed_out'; agent: TeamAgent }
  | { kind: 'declined' }
  | { kind: 'no_room'; size: ComputerSize }
  | { kind: 'not_started'; agent: TeamAgent }
  | { kind: 'refunded' }
  | { kind: 'refused'; reason: AddRefusal };

/** Refusals that are neither a decline nor a full host. */
export type AddRefusal =
  | 'invalid'
  | 'not_enabled'
  | 'on_trial'
  | 'unavailable'
  | 'in_progress'
  | 'repository'
  | 'unknown';

/** How a refused invite reads in the dialog. */
export type Refusal =
  | { kind: 'declined' }
  | { kind: 'no_room' }
  | { kind: 'refused'; reason: AddRefusal };

/**
 * The dialog's reading of a refused invite: the purchase refusals the buy
 * dialog shares, then the invite's own.
 */
export function addRefusal(error: unknown): Refusal {
  const shared = purchaseRefusalOf(error);
  if (shared)
    return match(shared)
      .returnType<Refusal>()
      .with('PAYMENT_DECLINED', () => ({ kind: 'declined' }))
      .with('NO_ROOM', () => ({ kind: 'no_room' }))
      .with('TEAM_ON_TRIAL', () => ({ kind: 'refused', reason: 'on_trial' }))
      .with('INVITE_IN_PROGRESS', () => ({
        kind: 'refused',
        reason: 'in_progress',
      }))
      .exhaustive();
  if (!(error instanceof ThrownResultError))
    return { kind: 'refused', reason: 'unknown' };
  return match(error.errors[0]?.code)
    .returnType<Refusal>()
    .with('INVALID_AGENT', () => ({ kind: 'refused', reason: 'invalid' }))
    .with('AGENTS_NOT_ENABLED', () => ({
      kind: 'refused',
      reason: 'not_enabled',
    }))
    .with('COMPUTER_UNAVAILABLE', () => ({
      kind: 'refused',
      reason: 'unavailable',
    }))
    .with('REPOSITORY_FAILED', () => ({
      kind: 'refused',
      reason: 'repository',
    }))
    .otherwise(() => ({ kind: 'refused', reason: 'unknown' }));
}

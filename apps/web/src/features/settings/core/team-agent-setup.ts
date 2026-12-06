import { t } from '@app/lib/i18n';
import type { ComputerStatus } from '@service-auth/computers';
import type { TeamAgent } from '@service-auth/team-agents';
import { match } from 'ts-pattern';
import {
  failedSetupStage,
  type SetupStage,
  type SetupStageState,
  setupProblem,
  setupSettled,
  setupStages,
} from '../computers/core/setup-progress';

/**
 * Whether an agent teammate can answer, as its row and its DM say it:
 * running, still being set up, stopped by a failed setup, on a computer that
 * is off or not answering, or not running for another reason.
 */
export type TeamAgentRunState =
  | 'running'
  | 'setting_up'
  | 'setup_failed'
  | 'offline'
  | 'not_running';

/**
 * The agent's state from its computer, as the server reports it to every
 * member: a computer that stopped answering after setup is `unhealthy`.
 */
export function teamAgentRunState(
  agent: Pick<TeamAgent, 'status'>
): TeamAgentRunState {
  return (
    match(agent.status)
      .returnType<TeamAgentRunState>()
      .with('provisioning', 'starting', () => 'setting_up')
      .with('failed', () => 'setup_failed')
      .with('paused', 'unhealthy', () => 'offline')
      .with('released', () => 'not_running')
      .with('running', () => 'running')
      // A status a newer server sends reads as not running, never a crash.
      .exhaustive(() => 'not_running')
  );
}

/** A teammate that can't answer, as its DM, sidebar and Agents row say it. */
export function notRunningLabel(
  state: Exclude<TeamAgentRunState, 'running'>
): string {
  return match(state)
    .with('setting_up', () => t('teamAgents.statusProvisioning'))
    .with('setup_failed', () => t('teamAgents.statusSetupFailed'))
    .with('offline', () => t('teamAgents.statusOffline'))
    .with('not_running', () => t('teamAgents.statusNotRunning'))
    .exhaustive();
}

/**
 * The setup step an agent's computer is on, in the words of computer setup
 * ("Starting up"), while it is still being set up. The agent needs no Claude
 * sign-in to start, so that stage never counts.
 */
export function teamAgentSetupStep(
  computer: ComputerStatus | undefined
): string | undefined {
  if (!computer) return undefined;

  const current = setupStages(computer, {
    signIn: 'skipped',
    connected: false,
    signedIn: false,
  }).find((stage) => stage.state === 'current');
  return current?.label;
}

/** The agent's computer in the team's list, once it is bought. */
export function teamAgentComputer(
  agent: Pick<TeamAgent, 'computerId'>,
  computers: readonly ComputerStatus[] | undefined
): ComputerStatus | undefined {
  if (!agent.computerId) return undefined;
  return computers?.find((computer) => computer.id === agent.computerId);
}

/** A step of an agent's setup, as its DM lists them: its computer's, then its hello. */
export type AgentSetupStage = Omit<SetupStage, 'id'> & {
  id: SetupStage['id'] | 'brain';
};

/**
 * The steps from Add agent to the agent's hello, for its DM: the computer's
 * setup stages (creating, starting, connecting; the agent needs no
 * Claude sign-in) and then loading the agent's brain, until it starts and
 * says hello. Without its computer yet, creating it is the step under way.
 */
export function agentSetupStages(
  agent: Pick<TeamAgent, 'status'>,
  computer: ComputerStatus | undefined
): AgentSetupStage[] {
  const computerStages: AgentSetupStage[] = computer
    ? setupStages(computer, {
        signIn: 'skipped',
        connected: false,
        signedIn: false,
      }).filter((stage) => stage.id !== 'sign_in')
    : [
        {
          id: 'creating',
          label: t('computers.stepCreating'),
          state: agent.status === 'failed' ? 'failed' : 'current',
        },
      ];
  const computerUp = !!computer && setupSettled(computer);
  // The computer came up and connected, but the agent never started on it.
  const agentFailed = !!computer && failedSetupStage(computer) === 'agent';
  const helloState: SetupStageState = match(agent.status)
    .returnType<SetupStageState>()
    .with('running', () => 'done')
    .with('failed', () => (computerUp ? 'failed' : 'upcoming'))
    .with('provisioning', 'starting', 'unhealthy', () =>
      computerUp ? 'current' : 'upcoming'
    )
    // Not set up, so no hello is coming.
    .with('paused', 'released', () => 'upcoming')
    // A server-sent status (FE-35): one this client doesn't know isn't coming.
    .exhaustive(() => 'upcoming');
  return [
    ...computerStages,
    {
      id: 'brain',
      label: t('teamAgents.setupLoadBrain'),
      state: agentFailed ? 'failed' : helloState,
      ...(agentFailed && computer ? { detail: setupProblem(computer) } : {}),
    },
  ];
}

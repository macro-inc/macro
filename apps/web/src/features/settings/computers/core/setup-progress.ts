import { t } from '@app/lib/i18n';
import type { ComputerStatus, SetupStep } from '@service-auth/computers';
import { match } from 'ts-pattern';
import { SETUP_PHASES, setupPhaseIndex } from './computer-display';

/** A stage of getting a new computer to a working agent. */
export type SetupStageId = SetupStep | 'sign_in';

export type SetupStageState =
  | 'done'
  | 'current'
  | 'upcoming'
  | 'failed'
  /** Not needed: the agent runs on Macro credits. */
  | 'skipped';

export type SetupStage = {
  id: SetupStageId;
  label: string;
  state: SetupStageState;
  /** What is wrong, on a failed or stuck stage. */
  detail?: string;
};

/** "0:42", "12:05", "1:02:09". */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const seconds = total % 60;
  const minutes = Math.floor(total / 60) % 60;
  const hours = Math.floor(total / 3600);
  const pad = (value: number) => String(value).padStart(2, '0');
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(seconds)}`
    : `${minutes}:${pad(seconds)}`;
}

/**
 * When each computer's current setup step was first seen here, for an API
 * that reports the step but not when it began. The first step counts from
 * the purchase. Module-level so the row and the dialog agree, and a
 * reopened dialog keeps counting.
 */
const stepStarts = new Map<string, { step: string; at: number }>();

/**
 * When the current step began, as the API reports it (`setup.stepStartedAt`,
 * being added) or else as first seen here.
 */
export function setupStepStartedAt(computer: ComputerStatus): number {
  const reported: unknown = computer.setup
    ? Reflect.get(computer.setup, 'stepStartedAt')
    : undefined;
  if (typeof reported === 'string') {
    const at = Date.parse(reported);
    if (!Number.isNaN(at)) return at;
  }

  const step = currentStageId(computer);
  const known = stepStarts.get(computer.id);
  if (known && known.step === step) return known.at;
  const at =
    step === SETUP_PHASES[0] && !known
      ? new Date(computer.createdAt).getTime()
      : Date.now();
  stepStarts.set(computer.id, { step, at });
  return at;
}

/** Forget a computer's timing, once setup is over or in tests. */
export function forgetSetupTiming(computerId: string) {
  stepStarts.delete(computerId);
}

/** Setup is over for good: the computer is up, or gone. */
export function setupSettled(computer: ComputerStatus): boolean {
  return match(computer.status)
    .with(
      'ready',
      'unhealthy',
      'stopped',
      'starting',
      'stopping',
      'released',
      () => true
    )
    .with(
      'purchasing',
      'setting_up',
      'waiting_for_capacity',
      'failed',
      'needs_attention',
      () => false
    )
    .exhaustive(() => false);
}

function currentStageId(computer: ComputerStatus): SetupStageId {
  if (setupSettled(computer)) return 'ready';
  return SETUP_PHASES[setupPhaseIndex(computer)] ?? 'creating';
}

export function setupStageLabel(stage: SetupStageId): string {
  return match(stage)
    .with('creating', () => t('computers.stepCreating'))
    .with('booting', () => t('computers.stepBooting'))
    .with('connecting', () => t('computers.stepConnecting'))
    .with('sign_in', () => t('computers.stageSignIn'))
    .with('ready', () => t('computers.ready'))
    .exhaustive();
}

/** A stage that is behind the computer, in words that say it is done. */
export function setupStageDoneLabel(stage: SetupStageId): string {
  return match(stage)
    .with('creating', () => t('computers.stepCreatingDone'))
    .with('booting', () => t('computers.stepBootingDone'))
    .with('connecting', () => t('computers.stepConnectingDone'))
    .with('sign_in', () => t('computers.stageSignInDone'))
    .with('ready', () => t('computers.ready'))
    .exhaustive();
}

/**
 * The server's reason for a failed setup (`failureReason`, null until the
 * fail-fast Failed state lands in the API).
 */
export function setupFailureReason(
  computer: ComputerStatus
): string | undefined {
  const reason: unknown = Reflect.get(computer, 'failureReason');
  return typeof reason === 'string' && reason.trim() ? reason : undefined;
}

/**
 * Where a failed setup stopped, from the server's failure kind: the stage
 * that gave up, or `agent` when the computer came up and its agent teammate
 * didn't start on it (the step after Connected to Macro). Undefined when
 * the computer hasn't failed or the kind is unknown.
 */
export function failedSetupStage(
  computer: ComputerStatus
): SetupStageId | 'agent' | undefined {
  if (computer.status !== 'failed' || !computer.failure) return undefined;
  return (
    match(computer.failure)
      .returnType<SetupStageId | 'agent' | undefined>()
      .with('create', () => 'creating')
      .with('power', 'kept_crashing', () => 'booting')
      // Before the guest exists it was still being created.
      .with('host_lost', 'setup_exhausted', () =>
        computer.harnessId ? 'booting' : 'creating'
      )
      .with('agent_not_started', 'agent_unsupported', () => 'agent')
      // A kind a newer server adds (FE-35): fall back to the reported step.
      .exhaustive(() => undefined)
  );
}

/** Why a computer is not moving, when the API says so. */
export function setupProblem(computer: ComputerStatus): string | undefined {
  return match(computer.status)
    .with('failed', () =>
      [
        setupFailureReason(computer),
        failedSetupStage(computer) === 'agent'
          ? t('computers.agentStartFailedReason')
          : t('computers.setupFailedReason'),
      ]
        .filter(Boolean)
        .join(' ')
    )
    .with('needs_attention', () => t('computers.needsAttention'))
    .with('waiting_for_capacity', () => t('computers.waitingForCapacityHint'))
    .otherwise(() => undefined);
}

/** Whether the agent signs in to the team's own Claude account. */
export type SignInPlan = 'needed' | 'skipped' | 'undecided';

/**
 * The stages from purchase to a working agent, the same list on every
 * step: the three provisioning phases the API reports,
 * then the Claude sign-in, struck through when the agent runs on Macro's
 * Claude.
 */
export function setupStages(
  computer: ComputerStatus,
  options: {
    signIn: SignInPlan;
    /** The computer's runtime is connected, so sign-in can start. */
    connected: boolean;
    /** Claude is signed in (or credits chosen), so setup is complete. */
    signedIn: boolean;
  }
): SetupStage[] {
  const ids: SetupStageId[] = [...SETUP_PHASES, 'sign_in'];
  const settled = setupSettled(computer);
  const failed =
    computer.status === 'failed' || computer.status === 'needs_attention';
  const failedAt = failedSetupStage(computer);
  const current = settled
    ? options.signIn === 'needed' && !options.signedIn
      ? ids.indexOf('sign_in')
      : ids.length
    : failedAt === 'agent'
      ? // The computer's own stages all finished; its agent didn't start.
        ids.indexOf('sign_in')
      : failedAt
        ? ids.indexOf(failedAt)
        : setupPhaseIndex(computer);
  const problem = setupProblem(computer);

  return ids.map((id, index) => {
    const state: SetupStageState =
      id === 'sign_in' && options.signIn === 'skipped'
        ? 'skipped'
        : index < current
          ? 'done'
          : index === current
            ? failed
              ? 'failed'
              : 'current'
            : 'upcoming';
    const stuck = index === current && (failed || !!problem);
    return {
      id,
      label:
        state === 'done'
          ? setupStageDoneLabel(id)
          : state === 'skipped'
            ? t('computers.stageSkipped', { stage: setupStageLabel(id) })
            : setupStageLabel(id),
      state,
      detail:
        state === 'skipped'
          ? t('computers.signInSkipped')
          : id === 'sign_in' && state === 'current' && !options.connected
            ? t('computers.signInUnlocksLater')
            : stuck
              ? problem
              : undefined,
    };
  });
}

/** The stage setup is on, or stopped at: the one the header names. */
export function currentSetupStage(
  stages: readonly SetupStage[]
): SetupStage | undefined {
  return stages.find(
    (stage) => stage.state === 'current' || stage.state === 'failed'
  );
}

/**
 * The dialog header's one progress line, "Starting up · 0:24": the current
 * stage and how long it has taken, or what it waits for. Undefined once
 * nothing is left to do.
 */
export function setupProgressLine(
  computer: ComputerStatus,
  stages: readonly SetupStage[],
  elapsed: string | undefined
): string | undefined {
  const stage = currentSetupStage(stages);
  if (!stage) return undefined;
  const label =
    computer.status === 'waiting_for_capacity'
      ? t('computers.waitingForCapacity')
      : stage.label;
  return elapsed
    ? t('computers.progressLine', { stage: label, elapsed })
    : label;
}

/** "The host ran out of disk." as "the host ran out of disk", after a colon. */
function plainReason(reason: string): string {
  const trimmed = reason.trim().replace(/\.+$/, '');
  // Keep acronyms ("API", "AWS") as the server wrote them.
  const second = trimmed.charAt(1);
  return second && second === second.toLowerCase()
    ? trimmed.charAt(0).toLowerCase() + trimmed.slice(1)
    : trimmed;
}

function stageFailedHeadline(stage: SetupStageId | undefined): string {
  return match(stage)
    .with('creating', () => t('computers.failedCreating'))
    .with('booting', () => t('computers.failedBooting'))
    .with('connecting', () => t('computers.failedConnecting'))
    .with('sign_in', 'ready', undefined, () => t('computers.failedSetup'))
    .exhaustive();
}

/** Why setup stopped, as the dialog's banner says it. */
export type SetupFailure = {
  /** One line: "Couldn't create the computer: the host ran out of disk". */
  message: string;
  /** What happens next, behind Details. */
  details?: string;
  /** Retry setup starts it again. */
  retryable: boolean;
};

/**
 * A setup that stopped and will not move on its own: failed (Retry sets it
 * up again) or waiting on support. Undefined while setup is under way.
 */
export function setupFailure(
  computer: ComputerStatus,
  stages: readonly SetupStage[]
): SetupFailure | undefined {
  return match(computer.status)
    .returnType<SetupFailure | undefined>()
    .with('failed', () => {
      const agentFailed = failedSetupStage(computer) === 'agent';
      const headline = agentFailed
        ? t('computers.failedAgentStart')
        : stageFailedHeadline(currentSetupStage(stages)?.id);
      const reason = setupFailureReason(computer);
      return {
        message: reason
          ? t('computers.failedWithReason', {
              headline,
              reason: plainReason(reason),
            })
          : headline,
        details: agentFailed
          ? t('computers.agentStartFailedDetails')
          : t('computers.setupFailedDetails'),
        retryable: true,
      };
    })
    .with('needs_attention', () => ({
      message: t('computers.needsAttention'),
      retryable: false,
    }))
    .otherwise(() => undefined);
}

import type { EventContext } from '@macro-inc/muppet/core/agent';
import { stuckEvent, stuckLimits } from '../capabilities/heartbeat/stuck.ts';
import {
  diagnosisEvent,
  diagnosisLimits,
} from '../capabilities/telemetry/diagnosis.ts';
import type { Config } from '../context/config.ts';
import type { Profile } from './wake.ts';

const minute = 60_000;

type Limits = Pick<Profile, 'budgetUsd' | 'timeoutMs' | 'maxTurns'>;

/**
 * What a wake may spend and how long it may take, by the source of the
 * event that led to it. A reply run only talks, so it is short and cheap:
 * the next message in its conversation waits until it ends, and anything
 * longer is handed to a later run of its own with doLater.
 */
export const limits: Readonly<Record<string, Limits>> = {
  conversations: { budgetUsd: 3, timeoutMs: 5 * minute },
  // A listener's message: handle it (usually a reply) and stop.
  listeners: { budgetUsd: 3, timeoutMs: 10 * minute },
  // A listening session heard something, or ended: act on it and stop.
  listening: { budgetUsd: 3, timeoutMs: 10 * minute },
  schedules: { budgetUsd: 10, timeoutMs: 120 * minute },
  // A heartbeat's check on stale work: as short (`heartbeat/stuck.ts`).
  [stuckEvent]: {
    budgetUsd: stuckLimits.budgetUsd,
    timeoutMs: stuckLimits.timeoutMs,
    maxTurns: stuckLimits.maxTurns,
  },
  // A diagnosis of a failure: a few turns, cheap (`telemetry/diagnosis.ts`).
  [diagnosisEvent]: {
    budgetUsd: diagnosisLimits.budgetUsd,
    timeoutMs: diagnosisLimits.timeoutMs,
    maxTurns: diagnosisLimits.maxTurns,
  },
};

const otherwise: Limits = { budgetUsd: 10, timeoutMs: 60 * minute };

/** The longest any wake may run: no wake outlasts this. */
export const longestWakeMs = Math.max(
  otherwise.timeoutMs,
  ...Object.values(limits).map(({ timeoutMs }) => timeoutMs)
);

/** Every wake works in the agent's own repository, and nowhere else. */
export const profile =
  (config: Pick<Config, 'root'>) =>
  (event: EventContext): Profile => ({
    ...(limits[event.name] ?? otherwise),
    cwd: config.root,
    directories: [],
  });

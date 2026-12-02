/**
 * The work log's context: the agent's relay, its spans and log, and the wake
 * a script runs in. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { harnessTimeoutMs } from '../../context/harness.ts';
import type { Base } from '../../context/index.ts';
import { wakeVariable } from '../secrets/config.ts';
import type { WorkLogWire } from './wire.ts';

export type WorkLogPorts = WorkLogWire & {
  /** The wake a script's process runs in; none outside one. */
  readonly wakeId: () => string | undefined;
  /** A new row id. */
  readonly id: () => string;
};

/** The ports, for any area that writes rows (CAPTCHA, sign-in). */
export const workLogPorts = (
  base: Pick<Base, 'relay' | 'trace' | 'log'>
): WorkLogPorts => ({
  relay: base.relay,
  fetch: (request) => fetch(request),
  trace: base.trace,
  timeoutMs: harnessTimeoutMs,
  log: base.log,
  wakeId: () => {
    const given = process.env[wakeVariable];
    return given === undefined || given === '' ? undefined : given;
  },
  id: () => Bun.randomUUIDv7(),
});

export const workLogContext = (base: Base) =>
  behavior<Base>().decorate({ workLog: workLogPorts(base) });

export type WorkLogContext = ContextOf<ReturnType<typeof workLogContext>>;

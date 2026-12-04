/**
 * The steer area's context: the notes left for jobs and the record
 * of which wakes are running, built once on the agent's disk. A script's
 * process builds the same, so a script can steer a job or read its notes.
 */
import { createHash } from 'node:crypto';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { type WakeStops, wakeStops } from '../../agent/wake.ts';
import type { Base } from '../../context/index.ts';
import { wakeVariable } from '../secrets/config.ts';
import {
  notesDirectory,
  orphanedDirectory,
  owner,
  runningDirectory,
} from './config.ts';
import { deliverNotes } from './deliver.ts';
import { type Notes, notes } from './notes.ts';
import { type RunningWakes, runningWakes } from './running.ts';

export type SteerPorts = {
  readonly notes: Notes;
  readonly running: RunningWakes;
  readonly deliver: ReturnType<typeof deliverNotes>;
  /** The running wakes' stops, in the agent's process: a cancelled job's wake is stopped through it. */
  readonly stops: WakeStops;
  /** The wake this process runs in: a script's, from the running agent; undefined anywhere else. */
  readonly wakeId: () => string | undefined;
};

/** A request as a file name: its SHA-256, in hex. */
export const requestKey = (request: string): string =>
  createHash('sha256').update(request).digest('hex');

export const steerPorts = (
  base: Pick<Base, 'disk' | 'join' | 'state' | 'clock' | 'trace'>
): SteerPorts => {
  const directory = base.state.run(owner);
  const left = notes({
    disk: base.disk,
    join: base.join,
    directory: base.join(directory, notesDirectory),
    orphaned: base.join(directory, orphanedDirectory),
    clock: base.clock,
    id: () => Bun.randomUUIDv7(),
  });
  const running = runningWakes({
    disk: base.disk,
    join: base.join,
    directory: base.join(directory, runningDirectory),
    requestKey,
  });
  return {
    notes: left,
    running,
    deliver: deliverNotes({
      notes: left,
      running,
      clock: base.clock,
      trace: base.trace,
    }),
    stops: wakeStops(),
    wakeId: () => {
      const given = process.env[wakeVariable];
      return given === undefined || given === '' ? undefined : given;
    },
  };
};

export const steerContext = (ports: SteerPorts) =>
  behavior().decorate({ steer: ports });

export type SteerContext = ContextOf<ReturnType<typeof steerContext>>;

/**
 * At the agent's start, before any wake: no wake of an earlier process is
 * running, so their records go. Notes stay: they are a job's, and the job
 * runs again; one a taker claimed but never read goes back to waiting.
 * Never in a script's process.
 */
export const resetSteer = async (
  ports: Pick<SteerPorts, 'running' | 'notes'>
): Promise<{ readonly running: number; readonly recovered: number }> => ({
  running: await ports.running.reset(),
  recovered: await ports.notes.recover(),
});

/**
 * The steer area's context: the notes left for running wakes and the record
 * of which wakes are running, built once on the agent's disk. A script's
 * process builds the same, so a script can steer a job or read its notes.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { wakeVariable } from '../../context/children.ts';
import type { Base } from '../../context/index.ts';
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
  /** The wake this process runs in: a script's, from the running agent; undefined anywhere else. */
  readonly wakeId: () => string | undefined;
};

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
  return {
    notes: left,
    running: runningWakes({
      disk: base.disk,
      join: base.join,
      directory: base.join(directory, runningDirectory),
    }),
    deliver: deliverNotes({
      notes: left,
      clock: base.clock,
      trace: base.trace,
    }),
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
 * running, so their records and notes go. Never in a script's process.
 */
export const resetSteer = async (
  ports: Pick<SteerPorts, 'running' | 'notes'>
): Promise<{ readonly running: number; readonly notes: number }> => ({
  running: await ports.running.reset(),
  notes: await ports.notes.reset(),
});

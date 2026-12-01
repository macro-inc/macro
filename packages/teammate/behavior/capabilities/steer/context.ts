/**
 * The steer area's context: the notes left for running wakes and the record
 * of which wakes are running, built once on the agent's disk. A script's
 * process builds the same, so a script can steer a job or read its notes.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import { notesDirectory, owner, runningDirectory } from './config.ts';
import { deliverNotes } from './deliver.ts';
import { type Notes, notes } from './notes.ts';
import { type RunningWakes, runningWakes } from './running.ts';

export type SteerPorts = {
  readonly notes: Notes;
  readonly running: RunningWakes;
  readonly deliver: ReturnType<typeof deliverNotes>;
};

export const steerPorts = (
  base: Pick<Base, 'disk' | 'join' | 'state' | 'clock' | 'trace'>
): SteerPorts => {
  const directory = base.state.run(owner);
  const left = notes({
    disk: base.disk,
    join: base.join,
    directory: base.join(directory, notesDirectory),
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
  };
};

export const steerContext = (ports: SteerPorts) =>
  behavior().decorate({ steer: ports });

export type SteerContext = ContextOf<ReturnType<typeof steerContext>>;

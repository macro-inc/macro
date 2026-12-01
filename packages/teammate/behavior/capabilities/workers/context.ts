/**
 * The workers area's context: Macro's coding sessions as the agent's own
 * account, the records on disk and the watch schedule, built once. The only
 * file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import type { Base } from '../../context/index.ts';
import { owner, watchEvery, watchSchedule } from './config.ts';
import type { WorkersPorts } from './index.ts';
import { sdkCoding } from './macro.ts';
import { diskRecords } from './records.ts';

const startedDirectory = 'started';
const seenDirectory = 'seen';
const stopsDirectory = 'stopped';

/** The watch as a schedule: set while any worker runs, removed when none does. */
export const watching = (
  schedules: Pick<Schedules, 'set' | 'list' | 'remove'>
): WorkersPorts['watching'] => {
  const listed = async () =>
    (await schedules.list()).some(({ name }) => name === watchSchedule);
  return {
    ensure: async () => {
      if (await listed()) return;
      const set = await schedules.set(watchSchedule, {
        every: watchEvery,
        why: 'Checks on your coding workers and wakes you when one asks something, stalls, finishes a turn or ends.',
      });
      if (set.kind === 'invalid') throw new Error(set.error);
    },
    stop: async () => {
      if (await listed()) await schedules.remove(watchSchedule);
    },
  };
};

export const workersContext = (
  {
    macro,
    disk,
    join,
    state,
    config,
  }: Pick<Base, 'macro' | 'disk' | 'join' | 'state' | 'config'>,
  schedules: Pick<Schedules, 'set' | 'list' | 'remove'>
) => {
  const workers: WorkersPorts = {
    coding: sdkCoding({ macro, me: () => config.me }),
    records: diskRecords({
      disk,
      join,
      started: join(state.memory(owner), startedDirectory),
      seen: join(state.run(owner), seenDirectory),
      stops: join(state.run(owner), stopsDirectory),
    }),
    watching: watching(schedules),
    newId: () => crypto.randomUUID(),
  };
  return behavior<Base>().decorate({ workers });
};

export type WorkersArea = ContextOf<ReturnType<typeof workersContext>>;

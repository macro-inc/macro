/**
 * Who set each thing set earlier (a job, a schedule), sealed by the agent's
 * process for that thing (`Seals`), in the run bucket: never committed (an
 * origin names people). A seal holds only for what it was made for, so a
 * file copied onto another job or schedule is unverified.
 */
import { type OriginStore, Sealed } from '../agent/origin.ts';
import { type Disk, readJson } from './disk.ts';

/** A file per key (a job id, a schedule name) under `directory`. */
export const originStore = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'write' | 'read' | 'remove'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): OriginStore => {
  // A key is an id or a schedule's name: never a path of its own.
  const file = (key: string) =>
    join(directory, `${encodeURIComponent(key)}.json`);
  return {
    save: (key, sealed) =>
      disk.write(file(key), JSON.stringify(Sealed.parse(sealed))),
    read: (key) => readJson(disk, file(key), Sealed),
    remove: (key) => disk.remove(file(key)),
  };
};

/** The area the stores are kept under, in the run bucket. */
export const originsOwner = 'origins';
/** Where jobs' and schedules' origins are kept, under the run bucket's `origins`. */
export const originDirectories = {
  jobs: 'jobs',
  schedules: 'schedules',
} as const;

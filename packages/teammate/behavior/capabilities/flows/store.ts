/**
 * Flows on disk: each flow's `flow.json` (its versions, which runs, whether
 * it is parked) and one script per version, never rewritten; records of an
 * errand done once; and the log, read back. Pure over the `Disk` it is given.
 */
import type { Disk } from '../../context/disk.ts';
import { parseLines, readJson, writeJson } from '../../context/disk.ts';
import type { Log } from '../../context/log.ts';
import type { State } from '../../context/state.ts';
import {
  type FlowPaths,
  flowPaths,
  flowsDirectory,
  logStream,
} from './config.ts';
import { type FlowLogEntry, FlowLogLine } from './log.ts';
import { type FlowIndex, FlowIndexFile, nameProblems } from './model.ts';

export type FlowStore = {
  readonly paths: (name: string) => FlowPaths;
  /** The flow's index, or none when there is no such flow. Throws for one that can't be read. */
  readonly index: (name: string) => Promise<FlowIndex | undefined>;
  readonly writeIndex: (index: FlowIndex) => Promise<void>;
  /** A version's script, as saved. */
  readonly script: (
    name: string,
    version: number
  ) => Promise<string | undefined>;
  /** Writes a new version's script: refused if that version already has one. */
  readonly writeScript: (
    name: string,
    version: number,
    source: string
  ) => Promise<void>;
  /** Every flow's name, sorted. */
  readonly names: () => Promise<readonly string[]>;
  readonly writeRecord: (
    name: string,
    stamp: string,
    record: unknown
  ) => Promise<string>;
  /** Appends a line to the flows log. Never throws. */
  readonly append: (entry: FlowLogEntry) => Promise<void>;
  /** The log, oldest first. */
  readonly entries: () => Promise<readonly FlowLogEntry[]>;
};

export const flowStore = ({
  disk,
  join,
  state,
  log,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'create' | 'list' | 'exists'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly state: Pick<State, 'memory' | 'private' | 'run'>;
  readonly log: Log;
}): FlowStore => {
  const paths = (name: string) => {
    const problems = nameProblems(name);
    if (problems.length > 0) throw new Error(problems.join('; '));
    return flowPaths(state, join, name);
  };
  return {
    paths,
    index: async (name) => {
      const file = paths(name).index;
      if (!(await disk.exists(file))) return undefined;
      const index = await readJson(disk, file, FlowIndexFile);
      if (index === undefined)
        throw new Error(
          `${name}'s flow.json can't be read: fix it, or roll back with git`
        );
      return index;
    },
    writeIndex: (index) => writeJson(disk, paths(index.name).index, index),
    script: (name, version) => disk.read(paths(name).script(version)),
    writeScript: async (name, version, source) => {
      if (!(await disk.create(paths(name).script(version), source)))
        throw new Error(`${name} already has a version ${version}`);
    },
    names: async () => {
      const directory = flowsDirectory(state);
      const all = await disk.list(directory);
      const kept: string[] = [];
      for (const name of all)
        if (
          nameProblems(name).length === 0 &&
          (await disk.exists(flowPaths(state, join, name).index))
        )
          kept.push(name);
      return kept;
    },
    writeRecord: async (name, stamp, record) => {
      const file = paths(name).record(stamp);
      await writeJson(disk, file, record);
      return file;
    },
    append: (entry) => log.event(logStream, entry),
    entries: async () =>
      parseLines(FlowLogLine, await disk.read(log.file(logStream))),
  };
};

/**
 * The flows area's names, places and limits. Nothing else in the area names
 * a path: a flow's files are under `state/memory/flows/<name>/`, its records
 * under `state/private/flows/<name>/`, cookie jars under `state/run/flows/`
 * (never committed, encrypted), and its log is the `flows` stream.
 */
import type { State } from '../../context/state.ts';

/** The owner of the area's directories in every bucket. */
export const owner = 'flows';

/** The log stream every run, repair, optimize pass and version change is a line of. */
export const logStream = 'flows';

/** The relay route a script's process runs a flow through (`/local/flows/...`). */
export const routeName = 'flows';

/** A flow's versions and which one runs: `state/memory/flows/<name>/flow.json`. */
const indexFile = 'flow.json';
/** A version's script, beside it. Versions are never rewritten. */
const scriptPrefix = 'v';
const scriptSuffix = '.ts';
/** Where recordings of an errand done once go: they quote people, so `private`. */
const recordPrefix = 'record-';
const recordSuffix = '.json';
/** A flow's cookie jar, encrypted: `state/run/flows/jars/<name>.jar`. */
const jarsDirectory = 'jars';
const jarSuffix = '.jar';

/** The places of one flow's files. */
export type FlowPaths = {
  readonly directory: string;
  readonly index: string;
  readonly script: (version: number) => string;
  readonly record: (stamp: string) => string;
  readonly records: string;
  readonly jar: string;
};

export const flowPaths = (
  state: Pick<State, 'memory' | 'private' | 'run'>,
  join: (...parts: readonly string[]) => string,
  name: string
): FlowPaths => {
  const directory = join(state.memory(owner), name);
  const records = join(state.private(owner), name);
  return {
    directory,
    index: join(directory, indexFile),
    script: (version) =>
      join(directory, `${scriptPrefix}${version}${scriptSuffix}`),
    record: (stamp) => join(records, `${recordPrefix}${stamp}${recordSuffix}`),
    records,
    jar: join(state.run(owner), jarsDirectory, `${name}${jarSuffix}`),
  };
};

/** Where every flow's directory is. */
export const flowsDirectory = (state: Pick<State, 'memory'>): string =>
  state.memory(owner);

export const limits = {
  /** A goal is one line of at most this many characters. */
  goalChars: 200,
  /** A name: lower case letters, digits and dashes, up to this many. */
  nameChars: 48,
  /** Failed repairs in a row, since the flow last worked, before it is parked. */
  repairsBeforePark: 2,
  /** How far back `flowHealth` looks unless told. */
  healthDays: 7,
  /** The most days `flowHealth` looks back. */
  healthDaysMost: 90,
  /** The lines `flowLogs` returns unless told, and at most. */
  logsDefault: 50,
  logsMost: 500,
  /** An error message in the log is cut to this many characters. */
  errorChars: 500,
  /** The last failures `flowHealth` shows per flow. */
  failuresShown: 5,
  /** Steps a record keeps. */
  recordSteps: 200,
} as const;

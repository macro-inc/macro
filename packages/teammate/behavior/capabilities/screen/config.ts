/**
 * Where a take-over's files are: the harness's, under the agent's home
 * (`services/agent_harness_service/src/computers/screen/guest_files.rs`), and
 * the area's own record of what it handled. Nothing else in the area names a
 * path.
 */
import type { Config } from '../../context/config.ts';
import type { State } from '../../context/state.ts';

/** The owner of the area's state. */
export const owner = 'screen';

/** The log stream of take-overs: drive ids and outcomes, never names or notes. */
export const logStream = 'screen';

/** How often the harness's files are read for a change. */
export const pollMs = 1_000;

/**
 * The gate this runtime keeps while a person drives: its desktop and browser
 * steps refuse, so the harness needn't freeze the whole agent. The harness
 * reads it from `screenGate`; no file (an older runtime) means it freezes.
 */
export const gateVersion = '1';

export type ScreenConfig = {
  /** The harness's advisory: present while a person drives. */
  readonly advisory: string;
  /** The harness's record of the latest drive. */
  readonly drive: string;
  /** Where the runtime says it keeps the gate. */
  readonly gate: string;
  /** The last event every handler finished. */
  readonly acked: string;
  /** The drive a desktop or browser step was refused in, if any. */
  readonly interrupted: string;
  /** The drive a running job was told of, and carries on from by itself. */
  readonly resumed: string;
};

const harnessDirectory = 'state';
const advisoryFile = 'screen-driver';
const driveFile = 'screen-drive.json';
const gateFile = 'screen-gate';
const ackedFile = 'control.json';
const interruptedFile = 'interrupted.json';
const resumedFile = 'resumed.json';

export const screenConfig = ({
  config,
  state,
  join,
}: {
  readonly config: Pick<Config, 'home'>;
  readonly state: Pick<State, 'run'>;
  readonly join: (...parts: readonly string[]) => string;
}): ScreenConfig => ({
  advisory: join(config.home, harnessDirectory, advisoryFile),
  drive: join(config.home, harnessDirectory, driveFile),
  gate: join(config.home, harnessDirectory, gateFile),
  acked: join(state.run(owner), ackedFile),
  interrupted: join(state.run(owner), interruptedFile),
  resumed: join(state.run(owner), resumedFile),
});

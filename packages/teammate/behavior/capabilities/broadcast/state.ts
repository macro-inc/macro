/**
 * The area's state on disk: one file in its run bucket, written whole
 * (atomically) after each broadcast is decided and before it is
 * acknowledged, and again when a notice's wake has run, so a restart
 * resumes at the fence, still stopped, with its unread notices.
 */
import type { Disk } from '../../context/disk.ts';
import type { Log } from '../../context/log.ts';
import type { State } from '../../context/state.ts';
import { BroadcastState, initialState } from './broadcast.ts';
import { logStream, stateFile, stateOwner } from './config.ts';

export const broadcastStateFile = ({
  state,
  join,
}: {
  readonly state: Pick<State, 'run'>;
  readonly join: (...parts: readonly string[]) => string;
}): string => join(state.run(stateOwner), stateFile);

/** Where the state is, and where a state that can't be read is reported. */
export type StateFile = {
  readonly disk: Pick<Disk, 'read'>;
  readonly file: string;
  readonly log: Pick<Log, 'event'>;
};

/**
 * The state in `file`, or the initial one when there is none. One that
 * can't be read fails closed: stopped, and logged. The next pull's standing
 * says whether a stop really stands, and that state is written over it.
 */
export const readState = async ({
  disk,
  file,
  log,
}: StateFile): Promise<BroadcastState> => {
  const text = await disk.read(file);
  if (text === undefined) return initialState;
  const parsed = (() => {
    try {
      return BroadcastState.safeParse(JSON.parse(text));
    } catch {
      return undefined;
    }
  })();
  if (parsed?.success === true) return parsed.data;
  await log.event(logStream, {
    state_unreadable: file,
    reason: parsed === undefined ? 'not JSON' : 'not a broadcast state',
    read_as: 'stopped',
  });
  return { ...initialState, stopped: true };
};

export const writeState = (
  disk: Pick<Disk, 'write'>,
  file: string,
  state: BroadcastState
): Promise<void> => disk.write(file, `${JSON.stringify(state)}\n`);

/**
 * The state, read from disk once and then kept in memory, with one change
 * at a time, so the pull's handler and the notices' wakes never write over
 * each other. A change is written before it is kept: one that fails to
 * write leaves the state as it was.
 */
export type StateStore = {
  readonly change: <Result extends { readonly state: BroadcastState }>(
    step: (state: BroadcastState) => Result
  ) => Promise<Result>;
};

export const stateStore = ({
  disk,
  file,
  log,
}: StateFile & { readonly disk: Pick<Disk, 'read' | 'write'> }): StateStore => {
  let current: BroadcastState | undefined;
  let last: Promise<unknown> = Promise.resolve();
  return {
    change: (step) => {
      const next = last.then(async () => {
        const before = current ?? (await readState({ disk, file, log }));
        const result = step(before);
        if (result.state !== before) await writeState(disk, file, result.state);
        current = result.state;
        return result;
      });
      last = next.catch(() => undefined);
      return next;
    },
  };
};

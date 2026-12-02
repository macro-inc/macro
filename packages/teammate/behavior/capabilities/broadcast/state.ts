/**
 * The area's state on disk: one file in its run bucket, written whole
 * (atomically) after each broadcast is decided and before it is
 * acknowledged, and again when a notice's wake has run, so a restart
 * resumes at the fence, still stopped, with its unread notices.
 */
import type { Disk } from '../../context/disk.ts';
import type { State } from '../../context/state.ts';
import { BroadcastState, initialState } from './broadcast.ts';
import { stateFile, stateOwner } from './config.ts';

export const broadcastStateFile = ({
  state,
  join,
}: {
  readonly state: Pick<State, 'run'>;
  readonly join: (...parts: readonly string[]) => string;
}): string => join(state.run(stateOwner), stateFile);

/**
 * The state in `file`, or the initial one when there is none. One that
 * can't be read is the initial one too: the harness redelivers only what
 * was never acknowledged, and a standing stop is delivered again on pull.
 */
export const readState = async (
  disk: Pick<Disk, 'read'>,
  file: string
): Promise<BroadcastState> => {
  const text = await disk.read(file);
  if (text === undefined) return initialState;
  try {
    const parsed = BroadcastState.safeParse(JSON.parse(text));
    return parsed.success ? parsed.data : initialState;
  } catch {
    return initialState;
  }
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
}: {
  readonly disk: Pick<Disk, 'read' | 'write'>;
  readonly file: string;
}): StateStore => {
  let current: BroadcastState | undefined;
  let last: Promise<unknown> = Promise.resolve();
  return {
    change: (step) => {
      const next = last.then(async () => {
        const before = current ?? (await readState(disk, file));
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

/**
 * The browser's busy marker: while a step or a `withPage` run uses the
 * browser, a file of its own in the computer's busy directory says so. The
 * image's browser lease (`macro-agent-browser-lease`, `nix/macro-box`)
 * restarts the browser on a residential IP only once the directory holds no
 * fresh file, so a switch never lands in the middle of what the agent is
 * doing.
 *
 * Each use has its own file, since uses overlap (a script's `withPage`
 * beside the session's steps). A long use touches its file every
 * `refreshEveryMs`. When it ends its file becomes `<name>.linger`, kept
 * `lingerMs`, so the short gaps between the steps of one job don't count as
 * quiet, while the lease can still tell a use in flight (no suffix) from
 * one that just ended: a switch onto a residential IP that has waited long
 * enough goes ahead between steps, never during one. The lease
 * counts a file older than two minutes as left by a process that died. The
 * marker is advisory: one that can't be written never stops a step, and is
 * reported instead.
 */

/** How often a use that is still running touches its file: well inside the lease's two minutes. */
export const refreshEveryMs = 30_000;
/** How long a file stays after its use ends: longer than the pause between one job's steps. */
export const lingerMs = 20_000;

export type BusyFiles = {
  /** Creates the file, or touches it: its time is the use's latest sign of life. */
  readonly mark: (path: string) => Promise<void>;
  /** Removes the file; one already gone is fine. */
  readonly clear: (path: string) => Promise<void>;
};

export type BusyTimers = {
  /** Calls `run` every `milliseconds` until the returned function is called. */
  readonly every: (milliseconds: number, run: () => void) => () => void;
  /** Calls `run` once after `milliseconds`; what it returns never rejects. */
  readonly after: (milliseconds: number, run: () => Promise<void>) => void;
};

export type Busy = {
  /** Runs `use` with the browser marked busy. */
  readonly hold: <Value>(use: () => Promise<Value>) => Promise<Value>;
};

/** The suffix a use's file takes when the use ends, for its linger. */
export const lingerSuffix = '.linger';

/** Where no image watches the browser (a self-hosted agent): nothing to mark. */
export const unmarked: Busy = { hold: (use) => use() };

export const busyMarker = ({
  directory,
  join,
  files,
  timers,
  name,
  failed,
}: {
  /** The image's busy directory. */
  readonly directory: string;
  readonly join: (...parts: readonly string[]) => string;
  readonly files: BusyFiles;
  readonly timers: BusyTimers;
  /** A name no other use, in this process or another, has. */
  readonly name: () => string;
  /** Told when a file can't be marked or cleared. */
  readonly failed: (error: unknown) => void;
}): Busy => ({
  hold: async (use) => {
    const path = join(directory, name());
    // Marks run one after another, so the clear below comes after the last.
    let marked = files.mark(path).catch(failed);
    await marked;
    const stop = timers.every(refreshEveryMs, () => {
      marked = marked.then(() => files.mark(path)).catch(failed);
    });
    try {
      return await use();
    } finally {
      stop();
      // The linger file first, so the browser never looks quiet between
      // the two; its time is the use's end.
      const lingering = `${path}${lingerSuffix}`;
      marked = marked
        .then(() => files.mark(lingering))
        .catch(failed)
        .then(() => files.clear(path))
        .catch(failed);
      timers.after(lingerMs, () =>
        marked.then(() => files.clear(lingering)).catch(failed)
      );
    }
  },
});

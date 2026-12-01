/** Watching the disk, for sources that wake on a change. */
import { mkdirSync, watch } from 'node:fs';

/**
 * A directory's changes as a stream: any file written, renamed or removed in
 * it (or, `recursive`, under it) says "look again". Changes that come while the
 * last one is being handled fold into one: the reader lists it anyway.
 */
export const directoryChanges = (
  directory: string,
  { recursive = false }: { readonly recursive?: boolean } = {}
): AsyncIterable<void> => ({
  [Symbol.asyncIterator]: () => {
    let pending = false;
    let wake: (() => void) | undefined;
    let started = false;
    const start = (): void => {
      if (started) return;
      started = true;
      mkdirSync(directory, { recursive: true });
      // A watch that errors (the directory went, say) stops quietly: whoever
      // reads it has a scan of its own that still finds every change.
      watch(directory, { persistent: false, recursive }, () => {
        pending = true;
        wake?.();
      }).on('error', () => undefined);
    };
    return {
      next: async () => {
        start();
        while (!pending)
          await new Promise<void>((resolve) => {
            wake = resolve;
          });
        pending = false;
        return { done: false, value: undefined };
      },
    };
  },
});

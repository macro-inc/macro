/**
 * Why Restart to update refused: work a reload would cut off or lose (a call,
 * a recording, an upload or import, unsaved edits) holds reloads,
 * before saving or once saving or staging the web bundle finished.
 */
export const RESTART_BLOCKED_MESSAGE =
  'Finish or save your current work before restarting Macro.';

/** Owned by one Tauri provider; editors register saves while they are mounted. */
export function createNativeUpdatePreparation(options: {
  isBlocked(): boolean;
  flush(): Promise<void>;
}) {
  const saves = new Set<() => Promise<void>>();
  return {
    register(save: () => Promise<void>) {
      saves.add(save);
      return () => {
        saves.delete(save);
      };
    },
    async prepare() {
      if (options.isBlocked()) throw new Error(RESTART_BLOCKED_MESSAGE);
      await Promise.all([...saves].map((save) => save()));
      await options.flush();
      if (options.isBlocked()) throw new Error(RESTART_BLOCKED_MESSAGE);
    },
  };
}

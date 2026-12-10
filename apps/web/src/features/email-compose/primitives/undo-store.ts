type Restore<Snapshot> = (snapshot: Snapshot, mode?: 'notify') => void;

/** How long after Undo the box it reopens still counts as that send. */
export const UNDO_REOPEN_WINDOW_MS = 5_000;

/** Draft-keyed snapshots and reply-keyed remount recovery. No reactive or application state. */
export function createEmailUndoStore<Snapshot extends { draftId: string }>() {
  const sent = new Map<string, Snapshot>();
  const pending = new Map<string, Snapshot>();
  const reopened = new Map<string, { snapshot: Snapshot; at: number }>();
  // A box that opens later, e.g. stepping to the thread with j/k, is not
  // the one Undo reopened and must not take the keyboard.
  const reopen = (key: string, snapshot: Snapshot) => {
    reopened.set(key, { snapshot, at: Date.now() });
    if (reopened.size > 50) reopened.delete(reopened.keys().next().value!);
  };
  const listeners = new Map<string, Restore<Snapshot>>();
  const remember = (snapshot: Snapshot) => {
    sent.set(snapshot.draftId, snapshot);
    // Only the recent send toast offers Undo; keep a small bounded recovery history.
    if (sent.size > 50) sent.delete(sent.keys().next().value!);
  };
  return {
    remember,
    peek: (draftId: string) => sent.get(draftId),
    take(draftId: string) {
      const snapshot = sent.get(draftId);
      sent.delete(draftId);
      return snapshot;
    },
    takePending(key: string) {
      const snapshot = pending.get(key);
      pending.delete(key);
      return snapshot;
    },
    restore(key: string, snapshot: Snapshot) {
      const listener = listeners.get(key);
      if (listener) {
        listener(snapshot);
        return;
      }
      pending.set(key, snapshot);
      if (pending.size > 50) pending.delete(pending.keys().next().value!);
    },
    // The draft is already restored: a mounted box only needs to know, and
    // a box that mounts for it in the next few seconds opens it as the send
    // the user just undid.
    notifyMounted(key: string, snapshot: Snapshot) {
      const listener = listeners.get(key);
      if (listener) {
        listener(snapshot, 'notify');
        return;
      }
      reopen(key, snapshot);
    },
    reopen,
    // Not used up by the first box: the box can open before the restored
    // draft reaches it and remount when it does.
    recentlyReopened(key: string) {
      const entry = reopened.get(key);
      if (!entry) return;
      if (Date.now() - entry.at <= UNDO_REOPEN_WINDOW_MS) return entry.snapshot;
      reopened.delete(key);
    },
    register(key: string, listener: Restore<Snapshot>) {
      listeners.set(key, listener);
      return () => {
        if (listeners.get(key) === listener) listeners.delete(key);
      };
    },
  };
}

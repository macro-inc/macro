import { createStore, produce } from 'solid-js/store';

/**
 * The drives (lease ids) a view in this browser tab holds, with how many views
 * hold each. A tab can show one computer twice, in the teammate panel and in
 * the screen's own split, each on its own socket: the lease is on one of
 * them, and the other is still this tab, not "another tab". Module state on
 * purpose: its scope is the browser tab itself.
 */
const [held, setHeld] = createStore<Record<string, number>>({});

/** A view of this tab drives `leaseId`; the returned function lets go. */
export function holdTabDrive(leaseId: string): () => void {
  setHeld(leaseId, (count) => (count ?? 0) + 1);
  return () =>
    setHeld(
      produce((all) => {
        const count = (all[leaseId] ?? 0) - 1;
        if (count > 0) all[leaseId] = count;
        else delete all[leaseId];
      })
    );
}

/** Whether a view of this tab drives `leaseId`. */
export function tabDrives(leaseId: string): boolean {
  return (held[leaseId] ?? 0) > 0;
}

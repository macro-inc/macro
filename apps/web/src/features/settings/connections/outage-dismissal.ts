import { dismissedIdStorage } from '@app/lib/persistence';
import { makeEventListener } from '@solid-primitives/event-listener';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';

/**
 * Whether a notice applies now: `payload` is its id when a non-empty string
 * (it changes when the notice does).
 */
export type OutageFlag = {
  enabled: boolean;
  loading: boolean;
  payload: unknown;
};

const DEFAULT_STORAGE_KEY = 'macro:integrations-outage:dismissed';
/** Dispatched on window when this tab saves; other tabs see a storage event. */
const SAVED_EVENT = 'macro:integrations-outage-dismissed';

/**
 * Dismissal of a connections notice, remembered in localStorage by notice id
 * (the same store the system status banner uses). The id is the payload when
 * it is a non-empty string, else `fallbackId`. Every notice reads the one
 * stored id and follows saves in this tab and in others, so dismissing any
 * notice dismisses all of them. Once the notice loads gone, or with a
 * different id, the stored id has expired and is cleared, so the next one
 * shows again.
 */
export function useOutageDismissal(
  flag: Accessor<OutageFlag>,
  fallbackId: string,
  storageKey = DEFAULT_STORAGE_KEY
): { visible: () => boolean; dismiss: () => void } {
  const storage = dismissedIdStorage(storageKey);
  const [saves, setSaves] = createSignal(0);
  const saved = () => setSaves((count) => count + 1);
  makeEventListener(window, SAVED_EVENT, saved);
  makeEventListener(window, 'storage', (event) => {
    // A null key means another tab cleared storage.
    if (event.key === null || event.key === storageKey) saved();
  });
  const dismissedId = () => {
    saves();
    return storage.restore(undefined);
  };
  const setDismissedId = (id: string | undefined) => {
    storage.write(id);
    window.dispatchEvent(new Event(SAVED_EVENT));
  };

  const outageId = () => {
    const payload = flag().payload;
    return typeof payload === 'string' && payload ? payload : fallbackId;
  };
  const current = () => (flag().enabled ? outageId() : undefined);

  createEffect(
    on([() => flag().loading, current], ([loading, id]) => {
      if (!loading && dismissedId() !== undefined && dismissedId() !== id) {
        setDismissedId(undefined);
      }
    })
  );

  const visible = () => {
    const id = current();
    return id !== undefined && id !== dismissedId();
  };
  return { visible, dismiss: () => setDismissedId(current()) };
}

import { dismissedIdStorage, makePersistedState } from '@app/lib/persistence';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';

/** The outage notice's PostHog flag, as `useFeatureFlag` reads it. */
export type OutageFlag = {
  enabled: boolean;
  loading: boolean;
  payload: unknown;
};

/**
 * Dismissal of the integrations outage notice, remembered in localStorage by
 * outage id (the same store the system status banner uses). The id is the
 * flag's payload when PostHog gives it a non-empty string, else `fallbackId`.
 * Once the flag loads off, or with a different id, the stored id has expired
 * and is cleared, so the next outage shows again.
 */
export function useOutageDismissal(
  flag: Accessor<OutageFlag>,
  fallbackId: string,
  storageKey = 'macro:integrations-outage:dismissed'
): { visible: () => boolean; dismiss: () => void } {
  const [dismissedId, setDismissedId] = makePersistedState(
    createSignal<string>(),
    { storages: dismissedIdStorage(storageKey) }
  );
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

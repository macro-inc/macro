import { createStore } from 'solid-js/store';

export interface EventComposerCloseGuardOptions {
  confirmDiscard: () => Promise<boolean>;
  onBeforeClose?: () => void;
}

/**
 * One close decision shared by every dismissal path of one composer session.
 * Its state is reactive, so an effect that reads `needsConfirmation` (the
 * automatic reload hold) follows edits, saves and closes.
 */
export function createEventComposerCloseGuard(
  options: EventComposerCloseGuardOptions
) {
  const [state, setState] = createStore({
    saved: false,
    dirty: false,
    pending: false,
    closed: false,
    disposed: false,
  });
  const needsConfirmation = () => state.dirty && !state.saved && !state.closed;

  // Navigation asks first but leaves the draft intact until navigation commits.
  const confirmClose = async (): Promise<boolean> => {
    if (state.closed || state.disposed || state.pending) return false;
    setState('pending', true);
    try {
      if (needsConfirmation()) {
        const discard = await options.confirmDiscard();
        if (!discard) return false;
      }
      return !state.disposed;
    } finally {
      setState('pending', false);
    }
  };

  const completeClose = (finishClose: () => void): boolean => {
    if (state.closed || state.disposed) return false;
    options.onBeforeClose?.();
    finishClose();
    setState('closed', true);
    return true;
  };

  return {
    setDirty: (dirty: boolean) => {
      setState('dirty', dirty);
    },
    markSaved: () => {
      setState('saved', true);
    },
    needsConfirmation,
    confirmClose,
    completeClose,
    dispose: () => {
      setState('disposed', true);
    },
  };
}

import { fireAndForget } from '@core/util/fireAndForget';
import { makeEventListener } from '@solid-primitives/event-listener';
import { type Accessor, createEffect } from 'solid-js';

/**
 * Keeps the keyboard in place across a draft's Retry: the loading skeleton
 * holds it while the draft reloads, then Retry takes it back if the load fails
 * again, or the composer once the draft loads. Focus the user moved elsewhere
 * meanwhile stays there.
 */
export function createDraftLoadRetry(reload: () => unknown) {
  // From Retry until the reload settles into the composer or the error.
  let retrying = false;
  let holder: Element | null = null;
  const keyboardHere = () => {
    const active = document.activeElement;
    return !active || active === document.body || active === holder;
  };
  return {
    retry: () => {
      holder = document.activeElement;
      retrying = true;
      fireAndForget(reload(), 'email-compose');
    },
    /** The skeleton standing where Retry was while the draft reloads. */
    holdLoading: (skeleton: HTMLElement) => {
      if (!retrying || !keyboardHere()) return;
      skeleton.tabIndex = -1;
      skeleton.focus({ preventScroll: true });
      holder = skeleton;
    },
    /** Retry again, after the retried load failed. */
    holdRetry: (button: HTMLElement) => {
      if (retrying && keyboardHere()) button.focus({ preventScroll: true });
      retrying = false;
    },
    /** Whether the composer that loaded takes the keyboard; asked once, as it mounts. */
    takeFocus: () => {
      const take = retrying && keyboardHere();
      retrying = false;
      return take;
    },
  };
}

/**
 * Focuses a composer whose load the user retried once it can be edited: it
 * can mount while editing still waits on draft readers recovering from the
 * same failure. The user's next press or key ends the wait.
 */
export function focusOnceEditable(options: {
  editable: Accessor<boolean>;
  focus: () => void;
}) {
  let waiting = true;
  const listeners: Array<() => void> = [];
  const stop = () => {
    waiting = false;
    for (const clear of listeners.splice(0)) clear();
  };
  listeners.push(
    makeEventListener(document, 'pointerdown', stop, true),
    makeEventListener(document, 'keydown', stop, true)
  );
  createEffect(() => {
    if (!waiting || !options.editable()) return;
    const active = document.activeElement;
    if (!active || active === document.body) options.focus();
    stop();
  });
}

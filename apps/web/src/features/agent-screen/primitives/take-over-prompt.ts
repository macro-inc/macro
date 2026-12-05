import { type Accessor, createEffect, createSignal, on } from 'solid-js';

/**
 * The "Take control?" prompt a watcher gets by clicking, tapping or typing on
 * the picture. Open only while taking over is on offer; the input that opened
 * it never reaches the computer.
 */
export function createTakeOverPrompt(options: {
  offers: Accessor<boolean>;
  takeOver: () => void;
}) {
  const [requested, setRequested] = createSignal(false);

  // The offer ended (someone else took over, the screen dropped): a later
  // offer must not bring back a prompt asked for under this one.
  createEffect(
    on(
      options.offers,
      (offers) => {
        if (!offers) setRequested(false);
      },
      { defer: true }
    )
  );

  return {
    open: () => requested() && options.offers(),
    /** A watcher's click, tap or key on the picture. */
    request() {
      if (options.offers()) setRequested(true);
    },
    accept() {
      setRequested(false);
      if (options.offers()) options.takeOver();
    },
    cancel() {
      setRequested(false);
    },
  };
}

export type TakeOverPromptController = ReturnType<typeof createTakeOverPrompt>;

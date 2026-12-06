import { fireAndForget } from '@core/util/fireAndForget';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { createSignal } from 'solid-js';
import type { DriveRedesignHostActions } from '../context/drive-redesign-context';
import { createDriveRuntime } from './drive-runtime';

type AskAi = DriveRedesignHostActions['askAi'];
type AskAiContext = Parameters<AskAi>[0];

/**
 * Starts Drive's Ask AI from a button and reports whether a request is still
 * opening, so the button stays disabled until it settles. A failure is
 * reported under `surface`; one still opening when the button goes away is
 * left to finish unwatched.
 */
export function createDriveAskAi(askAi: AskAi, surface: string) {
  const runtime = createDriveRuntime(Layer.empty);
  const [pending, setPending] = createSignal(false);

  const opening = (context: AskAiContext) =>
    Effect.acquireUseRelease(
      Effect.sync(() => setPending(true)),
      () => Effect.promise(() => askAi(context)),
      () => Effect.sync(() => setPending(false))
    );

  const ask = (context: AskAiContext) => {
    if (pending()) return;
    fireAndForget(runtime.runOr(opening(context), undefined), surface);
  };

  return { pending, ask };
}

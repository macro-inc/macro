import { fireAndForget } from '@core/util/fireAndForget';
import * as Cause from 'effect/Cause';
import type * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import type * as Layer from 'effect/Layer';
import * as ManagedRuntime from 'effect/ManagedRuntime';
import { getOwner, onCleanup } from 'solid-js';

/**
 * Drive's Effect services, alive as long as the Solid owner that made them.
 * Every program it runs is a fiber in that lifetime: disposing the owner
 * interrupts what is still interruptible, closes the services' scopes, and
 * makes later runs answer their fallback.
 */
export type DriveRuntime<R> = {
  /** Runs a program; rejects with its failure. */
  run: <A, E>(effect: Effect.Effect<A, E, R>) => Promise<A>;
  /**
   * Runs a program, answering `fallback` when Drive's lifetime ended before
   * it finished; other failures reject.
   */
  runOr: <A, E, B>(
    effect: Effect.Effect<A, E, R>,
    fallback: B
  ) => Promise<A | B>;
  /** Runs a program that completes synchronously, such as reading a service. */
  runSync: <A, E>(effect: Effect.Effect<A, E, R>) => A;
  /** Starts a program without waiting for it. */
  fork: <A>(effect: Effect.Effect<A, never, R>) => void;
  isDisposed: () => boolean;
};

export function createDriveRuntime<R, E>(
  layer: Layer.Layer<R, E>
): DriveRuntime<R> {
  const runtime = ManagedRuntime.make(layer);
  let disposed = false;
  if (getOwner()) {
    onCleanup(() => {
      disposed = true;
      fireAndForget(runtime.dispose(), 'drive-runtime-dispose');
    });
  }

  async function runOr<A, Err, B>(
    effect: Effect.Effect<A, Err, R>,
    fallback: B
  ): Promise<A | B> {
    if (disposed) return fallback;
    const exit = await runtime.runPromiseExit(effect);
    if (Exit.isSuccess(exit)) return exit.value;
    if (disposed || Cause.hasInterruptsOnly(exit.cause)) return fallback;
    throw Cause.squash(exit.cause);
  }

  return {
    run: (effect) => runtime.runPromise(effect),
    runOr,
    runSync: (effect) => runtime.runSync(effect),
    fork: (effect) => {
      if (!disposed) runtime.runFork(effect);
    },
    isDisposed: () => disposed,
  };
}

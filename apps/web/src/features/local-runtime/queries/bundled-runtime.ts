import { fireAndForget } from '@core/util/fireAndForget';
import { isDesktopPlatform } from '@core/util/platform';
import { type MacrodSupport, macrodSupport } from '@macro/tauri/macrod';
import { ResultAsync } from 'neverthrow';
import { type Accessor, createSignal, onCleanup, onMount } from 'solid-js';
import type { BundledRuntime } from '../core/setup';

export type BundledRuntimeProbe = {
  isDesktop: () => boolean;
  support: () => Promise<MacrodSupport>;
};

const PRODUCTION_PROBE: BundledRuntimeProbe = {
  isDesktop: isDesktopPlatform,
  support: macrodSupport,
};

/**
 * Whether this app can set up its own bundled macrod. The web app and a
 * desktop build without the daemon (or too old to have its commands) cannot,
 * and set up a machine with the standalone install steps instead.
 */
export async function probeBundledRuntime(
  probe: BundledRuntimeProbe = PRODUCTION_PROBE
): Promise<BundledRuntime> {
  if (!probe.isDesktop()) return { kind: 'unavailable' };
  const support = await ResultAsync.fromPromise(probe.support(), () => null);
  if (support.isErr() || !support.value.supported) {
    return { kind: 'unavailable' };
  }
  return {
    kind: 'available',
    defaultWorkspace: support.value.defaultWorkspace ?? undefined,
  };
}

/** {@link probeBundledRuntime} once on mount, `checking` until it answers. */
export function useBundledRuntime(): Accessor<BundledRuntime> {
  const [runtime, setRuntime] = createSignal<BundledRuntime>(
    isDesktopPlatform() ? { kind: 'checking' } : { kind: 'unavailable' }
  );
  onMount(() => {
    if (runtime().kind !== 'checking') return;
    let disposed = false;
    onCleanup(() => {
      disposed = true;
    });
    fireAndForget(
      (async () => {
        const result = await probeBundledRuntime();
        if (!disposed) setRuntime(result);
      })(),
      'local-runtime.bundled-probe'
    );
  });
  return runtime;
}

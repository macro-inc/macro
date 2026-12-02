import { isCacheNavigationCancellation } from '@graphql-cache/host/navigation-error';
import { Telemetry } from '@macro-inc/observability';

/**
 * Starts `work` without waiting for it, reporting a rejection to Telemetry
 * under `surface`. Use it when nothing needs the result and a failure needs no
 * recovery; when it does (reset state, show a toast), handle the rejection
 * where the work starts instead. A page navigating away cancels its cache
 * work by design, so that rejection is not reported.
 */
export function fireAndForget(work: unknown, surface: string): void {
  Promise.resolve(work).catch((error: unknown) => {
    if (isCacheNavigationCancellation(error)) return;
    Telemetry.error(error, { surface });
  });
}

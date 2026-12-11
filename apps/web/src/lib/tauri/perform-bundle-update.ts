import { perfMark } from '@app/observability/perf-marks';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';
import { invoke } from './invoke';

export type BundleUpdateTrigger =
  | 'settings'
  | 'backgrounded'
  | 'wifi_dialog'
  | 'auto_apply';

/**
 * Asks the native updater to switch to the downloaded bundle, which reloads
 * this webview before the call returns. The phase is recorded first so a
 * launch that stalls in the switch names it; the next document records the
 * switch landing.
 */
export async function performBundleUpdate(
  trigger: BundleUpdateTrigger
): Promise<boolean> {
  perfMark('bundle.update-requested');
  return Telemetry.span('bundle.update.perform', async (span) => {
    span.setAttr('bundle.update.trigger', trigger);
    const applied = await ResultAsync.fromPromise(
      invoke<boolean>('perform_update'),
      (error: unknown) => error
    );
    if (applied.isErr()) {
      span.setAttr('bundle.update.outcome', 'error');
      span.error('Bundle update failed to apply');
      throw applied.error;
    }
    span.setAttr(
      'bundle.update.outcome',
      applied.value ? 'reloading' : 'not_applied'
    );
    return applied.value;
  });
}

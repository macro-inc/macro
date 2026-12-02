import type { Report as NativeUpdateReport } from '@app/observability/generated/native-update';
import { reportNativeUpdate } from '@app/observability/native-update';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { isPlatform } from '@core/util/platform';
import { hasAutomaticReloadHolds } from '@core/util/reloadForNewerBuild';
import { Telemetry } from '@macro-inc/observability';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { createSignal, onCleanup, onMount } from 'solid-js';
import { match } from 'ts-pattern';
import type { Snapshot, Status } from './generated/native-update-status';
import {
  createNativeUpdatePreparation,
  RESTART_BLOCKED_MESSAGE,
} from './native-update-preparation';
import { stageDeployedBundle } from './stage-bundle';

/**
 * The host's `Snapshot`. Binaries from before failed installs were reported
 * send the status alone, without `failedInstallVersion`.
 */
export type NativeUpdateStatus = Status &
  Partial<Pick<Snapshot, 'failedInstallVersion'>>;

/**
 * True while the previous launch's failed install is being tried again: the
 * update is downloading again or is ready. A check alone may find nothing to
 * install, so it doesn't count.
 */
export function retryingFailedInstall(status: NativeUpdateStatus): boolean {
  if (!status.failedInstallVersion) return false;
  return status.status === 'Downloading' || status.status === 'Ready';
}

export function nativeUpdateDescription(status: NativeUpdateStatus): string {
  if (retryingFailedInstall(status)) {
    return status.status === 'Ready'
      ? "The last app update couldn't be installed. Restart to try again."
      : "The last app update couldn't be installed. Downloading it again…";
  }
  return match(status)
    .with(
      { status: 'Disabled' },
      () => 'Download the latest Macro app to update.'
    )
    .with(
      { status: 'Idle' },
      () => 'Macro checks for app updates automatically.'
    )
    .with({ status: 'Checking' }, () => 'Checking for an app update…')
    .with({ status: 'Downloading' }, () => 'Downloading an app update…')
    .with(
      { status: 'Ready' },
      () => 'An app update is ready. It will install when you quit Macro.'
    )
    .with({ status: 'Installing' }, () => 'Installing the app update…')
    .with({ status: 'Error' }, (value) => value.data.message)
    .exhaustive();
}

const TAKE_REPORTS = 'take_native_update_reports';

/** Desktop lifecycle integration, scoped to the Tauri provider. */
export function createNativeUpdates(flush: () => Promise<void>) {
  const preparation = createNativeUpdatePreparation({
    isBlocked: hasAutomaticReloadHolds,
    flush,
  });
  const [preparing, setPreparing] = createSignal(false);
  const [status, setStatus] = createSignal<NativeUpdateStatus>({
    status: 'Disabled',
    failedInstallVersion: null,
  });
  let disposed = false;
  let unsubscribe = () => {};
  let unsubscribeReports = () => {};

  async function restart() {
    if (status().status !== 'Ready' || preparing()) return;
    let timeout: ReturnType<typeof setTimeout> | undefined;
    try {
      setPreparing(true);
      // Fetch the deployed web bundle while saves finish, so the new version
      // starts on it instead of asking for another restart. Work that blocks
      // the restart would only leave a download behind.
      const staging = hasAutomaticReloadHolds()
        ? undefined
        : stageDeployedBundle();
      await Promise.race([
        preparation.prepare(),
        new Promise<never>((_, reject) => {
          timeout = setTimeout(
            () =>
              reject(
                new Error(
                  'Saving is taking longer than expected. Try restarting again after your changes finish saving.'
                )
              ),
            15_000
          );
        }),
      ]);
      await staging;
      // A call, upload or import may have started while the bundle downloaded.
      if (hasAutomaticReloadHolds())
        throw new Error(RESTART_BLOCKED_MESSAGE);
      await invoke('restart_native_update');
    } catch (error) {
      setPreparing(false);
      toast.failure(
        error instanceof Error
          ? error.message
          : 'Could not restart Macro. Try again after your changes finish saving.'
      );
    } finally {
      clearTimeout(timeout);
    }
  }

  function receive(next: NativeUpdateStatus) {
    if (disposed) return;
    setStatus(next);
  }

  async function initialize() {
    let receivedEvent = false;
    try {
      const stop = await listen<NativeUpdateStatus>(
        'native-update-status',
        (event) => {
          receivedEvent = true;
          receive(event.payload);
        }
      );
      if (disposed) {
        // UnlistenFn returns the unlisten IPC promise despite its void type.
        fireAndForget(stop(), 'native-updates');
        return;
      }
      unsubscribe = () => fireAndForget(stop(), 'native-updates');
      const current = await invoke<NativeUpdateStatus>(
        'get_native_update_status'
      );
      if (!receivedEvent) receive(current);
    } catch {
      // Older binaries can load this OTA bundle but do not have the command.
      // They retain the existing manual native-upgrade flow.
    }
  }

  /** Sends the check and install outcomes the host has collected. */
  async function drainReports() {
    let reports: NativeUpdateReport[];
    try {
      reports = await invoke<NativeUpdateReport[]>(TAKE_REPORTS);
    } catch (error) {
      // Older binaries do not report update outcomes.
      if (error !== `Command ${TAKE_REPORTS} not found`)
        Telemetry.error(error, { surface: 'native-updates' });
      return;
    }
    // The host has already let go of these; one bad report must not drop the rest.
    for (const report of reports) {
      try {
        reportNativeUpdate(report);
      } catch (error) {
        Telemetry.error(error, { surface: 'native-updates' });
      }
    }
  }

  async function initializeReports() {
    try {
      const stop = await listen('native-update-report', () =>
        fireAndForget(drainReports(), 'native-updates')
      );
      if (disposed) {
        fireAndForget(stop(), 'native-updates');
        return;
      }
      unsubscribeReports = () => fireAndForget(stop(), 'native-updates');
    } catch (error) {
      Telemetry.error(error, { surface: 'native-updates' });
      return;
    }
    // Reports from before this document listened, such as the last install.
    await drainReports();
  }

  onMount(() => {
    if (!isPlatform('desktop')) return;
    fireAndForget(initialize(), 'native-updates');
    fireAndForget(initializeReports(), 'native-updates');
  });
  onCleanup(() => {
    disposed = true;
    unsubscribe();
    unsubscribeReports();
  });
  return {
    status,
    restart,
    preparing,
    registerPreparation: preparation.register,
    /** Saves registered editors and local query persistence. */
    prepare: preparation.prepare,
  };
}

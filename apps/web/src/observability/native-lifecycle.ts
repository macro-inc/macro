import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Attributes, Telemetry } from '@macro-inc/observability';
import type { DesktopSnapshot } from './desktop';
import { frontendInstanceId } from './frontend-instance';
import type { BundleStartup } from './generated/bundle-updater';
import {
  endedOnScreen,
  type LaunchCheckpoint,
  type LaunchRecord,
} from './launch-checkpoint';
import { reportNativeCrashes } from './native-crashes';
import {
  nativeDiagnosticsRetired,
  recoverableNativeFrontend,
} from './native-diagnostics';
import { consumeReloadIntent } from './reload';

/** Called once per document, including recovery after a WebContent termination. */
export function recordNativeWebviewStart(
  snapshot: DesktopSnapshot | undefined,
  documentLifecycle?: Attributes,
  launch?: LaunchCheckpoint
) {
  const bundleBuild = document
    .querySelector('meta[name="macro-bundle-build"]')
    ?.getAttribute('content');
  const navigation = performance.getEntriesByType('navigation')[0];
  // Native snapshots include this field on every platform, but only the iOS
  // and macOS termination callbacks record it. Other platforms remain unknown.
  const webContent =
    snapshot?.identity.os === 'ios' || snapshot?.identity.os === 'macos'
      ? snapshot.webContent
      : undefined;
  const attributes = {
    frontend_instance_id: frontendInstanceId,
    native_instance_id: snapshot?.identity.instanceId,
    native_version: snapshot?.identity.nativeVersion,
    native_diagnostics_available: snapshot !== undefined,
    native_termination_reporting_available: webContent !== undefined,
    native_web_content_terminations: webContent?.terminations,
    native_last_termination_ms: webContent?.lastTerminationMs ?? undefined,
    native_bundle_reload_dispatches: snapshot?.bundleReloads?.dispatches,
    native_bundle_reload_last_source:
      snapshot?.bundleReloads?.lastSource ?? undefined,
    native_bundle_reload_last_id:
      snapshot?.bundleReloads?.lastReloadId ?? undefined,
    native_bundle_reload_last_dispatch_ms:
      snapshot?.bundleReloads?.lastDispatchMs ?? undefined,
    native_breadcrumbs_available: snapshot?.recentEvents !== undefined,
    native_memory_warning_reporting_available:
      snapshot?.recentEvents?.memoryWarningReporting ?? false,
    native_breadcrumbs_dropped: snapshot?.recentEvents?.dropped,
    loaded_bundle_build: bundleBuild ?? undefined,
    web_version: import.meta.env.__APP_VERSION__,
    navigation_type:
      navigation && 'type' in navigation && typeof navigation.type === 'string'
        ? navigation.type
        : 'unknown',
  };
  // Include the native launch and termination count on subsequent exceptions.
  // These are runtime identifiers, not account data.
  analytics.posthog.register(attributes);
  const launchStart =
    launch &&
    startLaunch(launch, snapshot, attributes.navigation_type === 'reload');
  const startupAttributes = {
    ...attributes,
    ...documentLifecycle,
    ...consumeReloadIntent(),
    ...previousDocumentAttributes(snapshot, recoverableNativeFrontend()),
    ...bundleStartupAttributes(snapshot?.bundleStartup),
    ...launchStart?.attributes,
  };
  analytics.track('native_webview_started', startupAttributes);
  const span = Telemetry.span('native.webview.start');
  for (const [key, value] of Object.entries(startupAttributes)) {
    if (value !== undefined) span.setAttr(key, value);
  }
  span.end();
  launchStart?.finish();
  if (snapshot && !nativeDiagnosticsRetired())
    reportRecoveredEvents(snapshot, recoverableNativeFrontend());
  // After `register`, so the crashes carry this launch's native attributes.
  fireAndForget(reportNativeCrashes(), 'native-crash-reports');
}

type NativeEnd = {
  current: LaunchRecord;
  now: number;
  webContentTerminatedAtMs: number | undefined;
};

/**
 * Ties this launch's record to its native process: the attributes say where
 * the previous launch stopped, and `finish` reports what the start span
 * should not wait for.
 */
function startLaunch(
  launch: LaunchCheckpoint,
  snapshot: DesktopSnapshot | undefined,
  reloaded: boolean
) {
  const reloads = snapshot?.bundleReloads;
  const end: NativeEnd = {
    current: launch.noteNativeStart({
      nativeInstanceId: snapshot?.identity.instanceId,
      bundleReloadId: reloads?.lastReloadId ?? undefined,
      bundleReloadSource: reloads?.lastSource ?? undefined,
      reloaded,
    }),
    now: Date.now(),
    webContentTerminatedAtMs:
      snapshot?.webContent?.lastTerminationMs ?? undefined,
  };
  return {
    attributes: {
      ...(launch.previous && previousLaunchAttributes(launch.previous, end)),
      launch_unclean_exits_unreported: launch.unreported().length,
    },
    finish() {
      const source = end.current.bundleReloadSource;
      if (source)
        recordBundleReload(
          end.current,
          source,
          reloads?.lastDispatchMs ?? undefined
        );
      reportUncleanLaunches(launch, end);
    },
  };
}

/** Where an earlier launch last was, as code names and times. */
export function previousLaunchAttributes(
  previous: LaunchRecord,
  { current, now, webContentTerminatedAtMs }: NativeEnd
) {
  const sameNativeInstance =
    previous.nativeInstanceId !== undefined &&
    current.nativeInstanceId !== undefined
      ? previous.nativeInstanceId === current.nativeInstanceId
      : undefined;
  return {
    previous_launch_id: previous.id,
    previous_launch_ended_on_screen: endedOnScreen(previous),
    previous_launch_focused: previous.focused,
    previous_launch_same_native_instance: sameNativeInstance,
    // The process's WebContent died after this launch was last seen.
    previous_launch_web_content_terminated: sameNativeInstance
      ? webContentTerminatedAtMs !== undefined &&
        webContentTerminatedAtMs >= previous.seenAtMs
      : undefined,
    previous_launch_native_instance_id: previous.nativeInstanceId,
    previous_launch_web_version: previous.webVersion,
    previous_launch_route: previous.route,
    previous_launch_phase: previous.phase,
    previous_launch_cache_open: previous.cacheOpen,
    previous_launch_alive_ms: previous.seenAtMs - previous.startedAtMs,
    previous_launch_last_seen_after_phase_ms:
      previous.phaseAtMs === undefined
        ? undefined
        : previous.seenAtMs - previous.phaseAtMs,
    previous_launch_last_seen_after_cache_open_ms:
      previous.cacheOpenAtMs === undefined
        ? undefined
        : previous.seenAtMs - previous.cacheOpenAtMs,
    previous_launch_silent_ms: now - previous.seenAtMs,
    previous_launch_longest_stall_ms: previous.longestStallMs,
    previous_launch_longest_stall_route: previous.longestStallRoute,
    previous_launch_longest_stall_phase: previous.longestStallPhase,
    previous_launch_bundle_reload_source: previous.bundleReloadSource,
    previous_launch_bundle_reload_from_version:
      previous.bundleReloadFromVersion,
  };
}

/**
 * Reports launches that ended on screen. Each keeps its id, so a launch that
 * stalls again before the record settles reports duplicates a query can drop.
 * Dated now: trace backends drop spans days old.
 */
function reportUncleanLaunches(launch: LaunchCheckpoint, end: NativeEnd) {
  const unreported = launch.unreported();
  for (const previous of unreported) {
    const attributes = previousLaunchAttributes(previous, end);
    analytics.track('native_previous_launch_unclean_exit', attributes);
    Telemetry.recordSample(
      'native.previous_launch.unclean_exit',
      attributes,
      end.now
    );
  }
  launch.markReported(unreported.map((previous) => previous.id));
}

/**
 * The bundle switch landed: this document loaded after the native reload,
 * timed from its dispatch.
 */
function recordBundleReload(
  current: LaunchRecord,
  source: string,
  dispatchedAtMs: number | undefined
) {
  const span = Telemetry.span('native.bundle.reload', {
    startTime: dispatchedAtMs,
  });
  span.setAttr('bundle.reload.outcome', 'loaded');
  span.setAttr('bundle.reload.source', source);
  if (current.bundleReloadFromVersion)
    span.setAttr('bundle.reload.from_version', current.bundleReloadFromVersion);
  if (current.webVersion)
    span.setAttr('bundle.reload.to_version', current.webVersion);
  if (current.nativeReloadId)
    span.setAttr('bundle.reload.id', current.nativeReloadId);
  span.end();
}

/** How the native updater chose this launch's bundle, the same for every document in it. */
function bundleStartupAttributes(startup: BundleStartup | null | undefined) {
  return {
    native_bundle_startup_selection: startup?.selection,
    native_bundle_startup_saved_selection: startup?.savedSelection,
    native_bundle_startup_rejection: startup?.rejection ?? undefined,
    native_bundle_startup_read_error: startup?.readError ?? undefined,
    native_bundle_startup_dirs_found: startup?.bundleDirsFound,
    native_bundle_startup_dirs_removed: startup?.bundleDirsRemoved,
    native_bundle_startup_check_ms: startup?.savedBundleCheckMs ?? undefined,
  };
}

/** What the document this one replaced last opened, and its last memory warning. */
export function previousDocumentAttributes(
  snapshot: DesktopSnapshot | undefined,
  previousFrontend: string | undefined
) {
  const events =
    snapshot?.recentEvents?.events.filter(
      (entry) =>
        previousFrontend !== undefined &&
        entry.frontendInstanceId === previousFrontend
    ) ?? [];
  // Events are in sequence order; findLast is missing before iOS 15.4.
  const latest = (kind: string) =>
    [...events].reverse().find((entry) => entry.event.kind === kind);
  const navigation = latest('navigated');
  const breadcrumb =
    navigation?.event.kind === 'navigated' ? navigation.event : undefined;
  return {
    previous_document_last_route: breadcrumb?.route,
    previous_document_last_from_route: breadcrumb?.from_route ?? undefined,
    previous_document_last_entity_type: breadcrumb?.entity_type ?? undefined,
    previous_document_last_navigation_cause: breadcrumb?.cause,
    previous_document_last_navigation_at_ms: navigation?.timestampMs,
    previous_document_last_memory_warning_at_ms:
      latest('memory_warning')?.timestampMs,
  };
}

/** Recovered entries retain source identity/time; current signals identify their uploader. */
export function reportRecoveredEvents(
  snapshot: DesktopSnapshot,
  previousFrontend: string | undefined
) {
  const recent = snapshot.recentEvents;
  if (!recent || !previousFrontend) return;
  const key = 'macro-native-diagnostic-cursor';
  let after = 0;
  try {
    const saved = sessionStorage.getItem(key)?.split(':');
    if (saved?.[0] === snapshot.identity.instanceId) {
      const sequence = Number(saved[1]);
      if (Number.isSafeInteger(sequence) && sequence >= 0) after = sequence;
    }
  } catch {
    /* Recovery still works without session storage; duplicates retain event IDs. */
  }
  let latest = after;
  const entries = [
    ...recent.events,
    ...(recent.heartbeat ? [recent.heartbeat] : []),
  ].sort((a, b) => a.sequence - b.sequence);
  for (const entry of entries) {
    if (entry.frontendInstanceId !== previousFrontend) continue;
    if (entry.sequence <= after) continue;
    const attributes = {
      ...Object.fromEntries(
        Object.entries(entry.event).filter(([, value]) => value !== null)
      ),
      native_instance_id: snapshot.identity.instanceId,
      native_event_id: `${snapshot.identity.instanceId}:${entry.sequence}`,
      source_frontend_instance_id: entry.frontendInstanceId ?? undefined,
      recovered_by_frontend_instance_id: frontendInstanceId,
      native_event_timestamp_ms: entry.timestampMs,
      native_event_sequence: entry.sequence,
    };
    analytics.track('native_diagnostic_recovered', attributes);
    Telemetry.recordSample(
      'native.diagnostic.recovered',
      attributes,
      entry.timestampMs
    );
    latest = entry.sequence;
  }
  try {
    sessionStorage.setItem(key, `${snapshot.identity.instanceId}:${latest}`);
  } catch {
    /* Stable event IDs permit deduplication after storage loss. */
  }
}

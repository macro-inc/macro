import { invoke } from '@app/lib/tauri/invoke';
import { installedNativeBuild } from '@app/lib/tauri/native-build';
import { fireAndForget } from '@core/util/fireAndForget';
import { getPlatform, isTauri } from '@core/util/platform';
import {
  type Attribute,
  type Attributes,
  type ResourceAttributes,
  Telemetry,
} from '@macro-inc/observability';
import { raceTimeout } from '@solid-primitives/promise';
import { type Result, ResultAsync } from 'neverthrow';
import type {
  BundleReloadDiagnostics,
  BundleStartup,
} from './generated/bundle-updater';
import type { EventSnapshot } from './generated/native-diagnostics';

const PROCESS_ROLES = [
  'native',
  'web_content',
  'gpu',
  'network',
  'utility',
] as const;

export type ProcessMemory = {
  pid: number;
  /** `utility` comes only from Chromium (CEF) builds. */
  role: (typeof PROCESS_ROLES)[number];
  residentBytes: number;
  footprintBytes: number;
};

export type MemorySample = {
  sequence: number;
  timestampMs: number;
  processes: ProcessMemory[];
  frontendStatus: 'available' | 'partial' | 'unavailable';
  error: string | null;
};

export type DesktopSnapshot = {
  identity: {
    instanceId: string;
    recordingId: string | null;
    tracesUrl: string | null;
    nativeVersion: string;
    os: string;
    hostPid: number;
  };
  samples: MemorySample[];
  droppedSamples: number;
  /** Absent on binaries shipped before WebContent termination reporting. */
  webContent?: {
    terminations: number;
    lastTerminationMs: number | null;
  };
  bundleReloads?:
    | (Pick<BundleReloadDiagnostics, 'dispatches' | 'lastSource'> &
        Partial<BundleReloadDiagnostics>)
    | null;
  /** Absent on older binaries; null when startup skipped bundle storage. */
  bundleStartup?: BundleStartup | null;
  /** Absent on older native binaries; also gates the diagnostic write command. */
  recentEvents?: EventSnapshot;
};

type SampleSink = {
  recordSample: typeof Telemetry.recordSample;
  warn: typeof Telemetry.warn;
};

/** Preserve missing coverage instead of reporting unavailable memory as zero. */
export function memoryAttributes(sample: MemorySample): Attributes {
  const attributes: Attributes = {
    'macro.memory.timestamp_ms': sample.timestampMs,
    'macro.memory.frontend.status': sample.frontendStatus,
  };
  for (const role of PROCESS_ROLES) {
    const processes = sample.processes.filter(
      (process) => process.role === role
    );
    if (!processes.length) continue;
    attributes[`macro.memory.${role}.rss_bytes`] = processes.reduce(
      (sum, process) => sum + process.residentBytes,
      0
    );
    attributes[`macro.memory.${role}.footprint_bytes`] = processes.reduce(
      (sum, process) => sum + process.footprintBytes,
      0
    );
    attributes[`macro.memory.${role}.process_count`] = processes.length;
    attributes[`macro.memory.${role}.pids`] = processes.map(
      (process) => process.pid
    );
  }
  if (sample.frontendStatus !== 'unavailable') {
    attributes['macro.memory.frontend.footprint_bytes'] = sample.processes
      .filter((process) => process.role !== 'native')
      .reduce((sum, process) => sum + process.footprintBytes, 0);
  }
  if (
    sample.frontendStatus === 'available' &&
    sample.processes.some((p) => p.role === 'native')
  ) {
    attributes['macro.memory.app.footprint_bytes'] = sample.processes.reduce(
      (sum, process) => sum + process.footprintBytes,
      0
    );
  }
  return attributes;
}

const desktopResourceReaders: Record<
  string,
  (snapshot: DesktopSnapshot) => Attribute | undefined
> = {
  'service.instance.id': (snapshot) => snapshot.identity.instanceId,
  native_instance_id: (snapshot) => snapshot.identity.instanceId,
  'macro.recording.id': (snapshot) =>
    snapshot.identity.recordingId ?? undefined,
  'macro.recording.enabled': (snapshot) =>
    snapshot.identity.recordingId !== null,
  'macro.native.version': (snapshot) => snapshot.identity.nativeVersion,
  'macro.native.pid': (snapshot) => snapshot.identity.hostPid,
};

export function desktopResourceAttributes(
  snapshot: DesktopSnapshot
): Attributes;
export function desktopResourceAttributes(
  snapshot: Promise<DesktopSnapshot | undefined>
): ResourceAttributes;
export function desktopResourceAttributes(
  snapshot: DesktopSnapshot | Promise<DesktopSnapshot | undefined>
): ResourceAttributes {
  return {
    'app.runtime': 'tauri',
    'app.platform': getPlatform(),
    ...Object.fromEntries(
      Object.entries(desktopResourceReaders).map(([key, read]) => [
        key,
        snapshot instanceof Promise
          ? snapshot.then((value) => (value ? read(value) : undefined))
          : read(snapshot),
      ])
    ),
  };
}

/** Native samples keep their original times, including after a webview pause. */
export function createMemoryRecording(
  read: (afterSequence: number) => Promise<DesktopSnapshot>,
  sink: SampleSink,
  initialSequence = 0,
  saveSequence: (sequence: number) => void = () => {}
) {
  let sequence = initialSequence;
  let latest: MemorySample | undefined;
  let disposed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending = false;

  function accept(snapshot: DesktopSnapshot) {
    if (disposed) return;
    // Bootstrap reads the entire native buffer, even when this webview has a
    // saved cursor. Only report samples missing after our own cursor.
    const firstNewSample = snapshot.samples.find(
      (sample) => sample.sequence > sequence
    );
    const droppedSamples = firstNewSample
      ? firstNewSample.sequence - sequence - 1
      : 0;
    if (droppedSamples > 0) {
      sink.warn('Native memory recording buffer overflowed', {
        'macro.memory.dropped_samples': droppedSamples,
      });
    }
    for (const sample of snapshot.samples) {
      if (sample.sequence <= sequence) continue;
      latest = sample;
      sink.recordSample(
        'app.memory.sample',
        {
          ...memoryAttributes(sample),
          'macro.memory.sequence': sample.sequence,
        },
        sample.timestampMs
      );
      if (sample.error && sample.error !== lastError) {
        sink.warn('Native memory recording has incomplete coverage', {
          'macro.memory.error': sample.error,
        });
      }
      lastError = sample.error;
      sequence = sample.sequence;
      saveSequence(sequence);
    }
  }
  let lastError: string | null = null;

  async function poll() {
    if (disposed || pending) return;
    pending = true;
    try {
      accept(await read(sequence));
    } catch (error) {
      sink.warn('Unable to read native memory samples', {
        'error.message': error instanceof Error ? error.message : String(error),
      });
    } finally {
      pending = false;
      if (!disposed)
        timer = setTimeout(
          () => fireAndForget(poll(), 'desktop-memory-recording'),
          1000
        );
    }
  }

  return {
    accept,
    start: poll,
    attributes(): Attributes {
      if (!latest) return { 'macro.memory.status': 'pending' };
      const age = Math.max(0, Date.now() - latest.timestampMs);
      if (age > 5000) {
        return {
          'macro.memory.status': 'stale',
          'macro.memory.sample_age_ms': age,
        };
      }
      return {
        ...memoryAttributes(latest),
        'macro.memory.sequence': latest.sequence,
        'macro.memory.status': 'current',
        'macro.memory.sample_age_ms': age,
      };
    },
    dispose() {
      disposed = true;
      clearTimeout(timer);
    },
  };
}

/**
 * `macro.native.build` from what the binary reported: a positive integer, else
 * absent. 0 is the binary saying it could not read its own build.
 */
export function nativeBuildAttribute(build: unknown): number | undefined {
  return typeof build === 'number' && Number.isSafeInteger(build) && build > 0
    ? build
    : undefined;
}

/**
 * The native build for the resource, shared with the mail cache's lookup so it
 * costs no IPC of its own. Export waits for it, so it gives up after the same
 * deadline as the diagnostics snapshot.
 */
export async function readNativeBuildAttribute(): Promise<number | undefined> {
  // `raceTimeout` leaves a rejection of its input unhandled, so it races a
  // lookup that cannot reject.
  const build = await raceTimeout(lookupNativeBuild(), 3000);
  return build?.isOk() ? nativeBuildAttribute(build.value) : undefined;
}

async function lookupNativeBuild(): Promise<Result<unknown, undefined>> {
  return await ResultAsync.fromPromise(installedNativeBuild(), () => undefined);
}

/**
 * Native memory for the periodic runtime sample of a launch that is not
 * recording: one sample taken on request. A binary without the command leaves
 * the attributes out.
 */
export async function sampleNativeMemory(): Promise<Attributes> {
  // A hung call would hold every later runtime sample, so it gives up.
  const sample = await raceTimeout(requestNativeMemorySample(), 3000);
  if (!sample) return { 'macro.memory.status': 'timeout' };
  if (sample.isErr() || !sample.value) return {};
  return {
    ...memoryAttributes(sample.value),
    'macro.memory.status': 'current',
    ...(sample.value.error && { 'macro.memory.error': sample.value.error }),
  };
}

async function requestNativeMemorySample(): Promise<
  Result<MemorySample | null, undefined>
> {
  return await ResultAsync.fromPromise(
    invoke<MemorySample | null>('sample_desktop_memory'),
    () => undefined
  );
}

/**
 * Native memory for the runtime sample: a recording's latest sample, else one
 * taken on request on macOS, else none.
 */
export function nativeMemoryReader(
  snapshot: DesktopSnapshot | undefined,
  recording: { attributes(): Attributes } | undefined
): (() => Attributes | Promise<Attributes>) | undefined {
  if (recording) return () => recording.attributes();
  if (snapshot?.identity.os === 'macos') return sampleNativeMemory;
  return undefined;
}

export async function readDesktopDiagnostics(): Promise<
  DesktopSnapshot | undefined
> {
  if (!isTauri()) return undefined;
  let timeout: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      invoke<DesktopSnapshot>('read_desktop_diagnostics'),
      new Promise<never>((_, reject) => {
        timeout = setTimeout(
          () => reject(new Error('Native diagnostics timed out')),
          3000
        );
      }),
    ]);
  } catch (error) {
    // Older binaries may receive a newer frontend bundle without this command.
    console.warn('[telemetry] Native diagnostics unavailable', error);
    return undefined;
  } finally {
    clearTimeout(timeout);
  }
}

export function createDesktopMemoryRecording(snapshot: DesktopSnapshot) {
  const key = `macro-memory-sequence:${snapshot.identity.instanceId}`;
  let sequence = 0;
  try {
    const saved = Number(sessionStorage.getItem(key));
    if (Number.isSafeInteger(saved) && saved >= 0) sequence = saved;
  } catch {
    /* Storage may be disabled; telemetry still works. */
  }
  return createMemoryRecording(
    (afterSequence) =>
      invoke<DesktopSnapshot>('read_desktop_diagnostics', { afterSequence }),
    Telemetry,
    sequence,
    (value) => {
      try {
        sessionStorage.setItem(key, String(value));
      } catch {
        /* Best effort. */
      }
    }
  );
}

import { invoke } from '@tauri-apps/api/core';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  createMemoryRecording,
  type DesktopSnapshot,
  desktopResourceAttributes,
  type MemorySample,
  memoryAttributes,
  nativeBuildAttribute,
  nativeMemoryReader,
  sampleNativeMemory,
} from './desktop';

vi.mock('@core/util/platform', () => ({
  getPlatform: () => 'desktop',
  isTauri: () => true,
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

function sample(sequence = 1): MemorySample {
  return {
    sequence,
    timestampMs: 1000,
    frontendStatus: 'available',
    error: null,
    processes: [
      { pid: 1, role: 'native', residentBytes: 100, footprintBytes: 80 },
      { pid: 2, role: 'web_content', residentBytes: 300, footprintBytes: 250 },
      { pid: 3, role: 'gpu', residentBytes: 50, footprintBytes: 40 },
    ],
  };
}
function snapshot(samples: MemorySample[]): DesktopSnapshot {
  return {
    identity: {
      instanceId: 'launch-1',
      recordingId: 'recording-1',
      tracesUrl: 'http://localhost:4318/v1/traces',
      nativeVersion: '2.5.0',
      os: 'macos',
      hostPid: 1,
    },
    samples,
    droppedSamples: 0,
  };
}

afterEach(() => {
  vi.useRealTimers();
});

describe('desktop recording', () => {
  it('separates native, frontend, and app memory without pretending RSS is footprint', () => {
    expect(memoryAttributes(sample())).toMatchObject({
      'macro.memory.native.rss_bytes': 100,
      'macro.memory.native.footprint_bytes': 80,
      'macro.memory.frontend.footprint_bytes': 290,
      'macro.memory.app.footprint_bytes': 370,
    });
    const unavailable = {
      ...sample(),
      frontendStatus: 'unavailable' as const,
      processes: sample().processes.slice(0, 1),
    };
    expect(memoryAttributes(unavailable)).not.toHaveProperty(
      'macro.memory.frontend.footprint_bytes'
    );
    expect(memoryAttributes(unavailable)).not.toHaveProperty(
      'macro.memory.app.footprint_bytes'
    );
    expect(
      memoryAttributes({ ...sample(), frontendStatus: 'partial' })
    ).not.toHaveProperty('macro.memory.app.footprint_bytes');
  });

  it('reports Chromium renderer, GPU, and utility helpers under their own roles and in the frontend total', () => {
    const chromium: MemorySample = {
      ...sample(),
      processes: [
        { pid: 1, role: 'native', residentBytes: 100, footprintBytes: 80 },
        {
          pid: 2,
          role: 'web_content',
          residentBytes: 300,
          footprintBytes: 250,
        },
        {
          pid: 3,
          role: 'web_content',
          residentBytes: 200,
          footprintBytes: 150,
        },
        { pid: 4, role: 'gpu', residentBytes: 50, footprintBytes: 40 },
        { pid: 5, role: 'utility', residentBytes: 30, footprintBytes: 20 },
        { pid: 6, role: 'utility', residentBytes: 20, footprintBytes: 10 },
      ],
    };
    expect(memoryAttributes(chromium)).toMatchObject({
      'macro.memory.web_content.footprint_bytes': 400,
      'macro.memory.web_content.process_count': 2,
      'macro.memory.gpu.footprint_bytes': 40,
      'macro.memory.utility.rss_bytes': 50,
      'macro.memory.utility.footprint_bytes': 30,
      'macro.memory.utility.process_count': 2,
      'macro.memory.utility.pids': [5, 6],
      'macro.memory.frontend.footprint_bytes': 470,
      'macro.memory.app.footprint_bytes': 550,
    });
    expect(memoryAttributes(chromium)).not.toHaveProperty(
      'macro.memory.network.footprint_bytes'
    );
  });

  it('correlates launches independently of recordings and tags the native runtime', () => {
    const recorded = snapshot([]);
    expect(desktopResourceAttributes(recorded)).toMatchObject({
      'app.runtime': 'tauri',
      'app.platform': 'desktop',
      'service.instance.id': 'launch-1',
      'macro.recording.id': 'recording-1',
    });
    recorded.identity.recordingId = null;
    expect(desktopResourceAttributes(recorded)).toMatchObject({
      'macro.recording.enabled': false,
      'macro.recording.id': undefined,
    });
  });

  it('keeps known runtime attributes when asynchronous diagnostics are unavailable', async () => {
    const attributes = desktopResourceAttributes(Promise.resolve(undefined));
    expect(attributes['app.runtime']).toBe('tauri');
    expect(attributes['app.platform']).toBe('desktop');
    expect(await attributes['service.instance.id']).toBeUndefined();
    const recorded = desktopResourceAttributes(Promise.resolve(snapshot([])));
    expect(await recorded['service.instance.id']).toBe('launch-1');
    expect(await recorded['macro.recording.id']).toBe('recording-1');
  });

  it('exports each new sample once, preserves sample times, and expires stale readings', () => {
    vi.useFakeTimers();
    vi.setSystemTime(2000);
    const sink = { recordSample: vi.fn(), warn: vi.fn() };
    const save = vi.fn();
    const recording = createMemoryRecording(vi.fn(), sink, 1, save);
    recording.accept(snapshot([sample(1), sample(2)]));
    recording.accept(snapshot([sample(2)]));
    expect(sink.recordSample).toHaveBeenCalledTimes(1);
    expect(sink.recordSample).toHaveBeenCalledWith(
      'app.memory.sample',
      expect.objectContaining({ 'macro.memory.sequence': 2 }),
      1000
    );
    expect(save).toHaveBeenCalledWith(2);
    expect(recording.attributes()).toMatchObject({
      'macro.memory.sequence': 2,
      'macro.memory.status': 'current',
      'macro.memory.sample_age_ms': 1000,
    });
    vi.setSystemTime(7000);
    expect(recording.attributes()).toEqual({
      'macro.memory.status': 'stale',
      'macro.memory.sample_age_ms': 6000,
    });
    recording.dispose();
  });

  it('reports buffer loss and stops polling or accepting results after disposal', async () => {
    vi.useFakeTimers();
    let resolve!: (value: DesktopSnapshot) => void;
    const read = vi.fn(
      () =>
        new Promise<DesktopSnapshot>((r) => {
          resolve = r;
        })
    );
    const sink = { recordSample: vi.fn(), warn: vi.fn() };
    const recording = createMemoryRecording(read, sink);
    recording.accept({ ...snapshot([sample(9)]), droppedSamples: 8 });
    expect(sink.warn).toHaveBeenCalledWith(
      'Native memory recording buffer overflowed',
      { 'macro.memory.dropped_samples': 8 }
    );
    const started = recording.start();
    recording.dispose();
    resolve(snapshot([sample()]));
    await started;
    await vi.advanceTimersByTimeAsync(5000);
    expect(read).toHaveBeenCalledTimes(1);
    expect(sink.recordSample).toHaveBeenCalledTimes(1);
  });

  it('does not report buffer loss for samples already exported before a reload', () => {
    const sink = { recordSample: vi.fn(), warn: vi.fn() };
    const recording = createMemoryRecording(vi.fn(), sink, 10);
    recording.accept({
      ...snapshot([sample(9), sample(10), sample(11)]),
      droppedSamples: 8,
    });
    expect(sink.warn).not.toHaveBeenCalled();
    expect(sink.recordSample).toHaveBeenCalledTimes(1);
    recording.dispose();
  });
});

describe('native build', () => {
  it.each([
    [27, 27],
    [202610060012, 202610060012],
    [0, undefined],
    [undefined, undefined],
    [null, undefined],
    [-1, undefined],
    [2.5, undefined],
    ['27', undefined],
    [Number.NaN, undefined],
    [2 ** 53, undefined],
  ])('maps a reported build of %s to %s', (reported, attribute) => {
    expect(nativeBuildAttribute(reported)).toBe(attribute);
  });

  it('shares one native lookup with the mail cache and reads it from the debug info', async () => {
    vi.resetModules();
    vi.mocked(invoke).mockReset().mockResolvedValue({
      bundleBuild: 1,
      source: 'embedded',
      nativeBuild: 24,
    });
    const { readNativeBuildAttribute } = await import('./desktop');
    const { installedNativeBuild } = await import(
      '@app/lib/tauri/native-build'
    );
    expect(await readNativeBuildAttribute()).toBe(24);
    expect(await installedNativeBuild()).toBe(24);
    expect(invoke).toHaveBeenCalledOnce();
    expect(invoke).toHaveBeenCalledWith('get_bundle_debug_info');
  });

  it('leaves the build absent when the binary fails or never answers', async () => {
    vi.resetModules();
    const unhandled = vi.fn();
    process.on('unhandledRejection', unhandled);
    vi.mocked(invoke).mockReset().mockRejectedValue(new Error('not found'));
    let { readNativeBuildAttribute } = await import('./desktop');
    expect(await readNativeBuildAttribute()).toBeUndefined();
    await new Promise((resolve) => setTimeout(resolve, 0));
    process.off('unhandledRejection', unhandled);
    expect(unhandled).not.toHaveBeenCalled();
    // A failed call is not kept: the next reader asks the binary again.
    vi.mocked(invoke).mockResolvedValue({ nativeBuild: 24 });
    expect(await readNativeBuildAttribute()).toBe(24);
    expect(invoke).toHaveBeenCalledTimes(2);

    vi.resetModules();
    vi.useFakeTimers();
    vi.mocked(invoke)
      .mockReset()
      .mockReturnValue(new Promise(() => {}));
    ({ readNativeBuildAttribute } = await import('./desktop'));
    const build = readNativeBuildAttribute();
    await vi.advanceTimersByTimeAsync(3000);
    expect(await build).toBeUndefined();
  });

  it('reads a recording, else samples on demand on macOS only', () => {
    const recording = {
      attributes: () => ({ 'macro.memory.status': 'current' }),
    };
    const macos = snapshot([]);
    expect(nativeMemoryReader(macos, recording)?.()).toEqual({
      'macro.memory.status': 'current',
    });
    macos.identity.recordingId = null;
    expect(nativeMemoryReader(macos, undefined)).toBe(sampleNativeMemory);
    const linux = snapshot([]);
    linux.identity.os = 'linux';
    expect(nativeMemoryReader(linux, undefined)).toBeUndefined();
    expect(nativeMemoryReader(undefined, undefined)).toBeUndefined();
  });

  it('samples native memory on demand and leaves it out when the binary cannot', async () => {
    vi.mocked(invoke).mockReset().mockResolvedValue(sample(0));
    expect(await sampleNativeMemory()).toMatchObject({
      'macro.memory.native.footprint_bytes': 80,
      'macro.memory.frontend.footprint_bytes': 290,
      'macro.memory.frontend.status': 'available',
      'macro.memory.status': 'current',
    });
    vi.mocked(invoke).mockResolvedValue({
      ...sample(0),
      frontendStatus: 'unavailable',
      error: 'process enumeration: denied',
    });
    expect(await sampleNativeMemory()).toMatchObject({
      'macro.memory.status': 'current',
      'macro.memory.error': 'process enumeration: denied',
    });
    vi.mocked(invoke).mockResolvedValue(sample(0));
    expect(await sampleNativeMemory()).not.toHaveProperty(
      'macro.memory.sequence'
    );
    expect(invoke).toHaveBeenCalledWith('sample_desktop_memory');

    vi.mocked(invoke).mockReset().mockRejectedValue(new Error('not found'));
    expect(await sampleNativeMemory()).toEqual({});
    vi.mocked(invoke).mockReset().mockResolvedValue(null);
    expect(await sampleNativeMemory()).toEqual({});

    vi.useFakeTimers();
    vi.mocked(invoke)
      .mockReset()
      .mockReturnValue(new Promise(() => {}));
    const hung = sampleNativeMemory();
    await vi.advanceTimersByTimeAsync(3000);
    expect(await hung).toEqual({ 'macro.memory.status': 'timeout' });
  });
});

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { MainThreadHang } from './generated/native-hangs';
import { reportMainThreadHangs } from './native-hangs';

const mocks = vi.hoisted(() => ({
  track: vi.fn(),
  recordSample: vi.fn(),
  invoke: vi.fn(),
}));
vi.mock('@app/lib/analytics', () => ({
  analytics: { track: mocks.track },
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { recordSample: mocks.recordSample },
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }));

const HANG: MainThreadHang = {
  startedAtMs: 1_000,
  durationMs: 20_400,
  stack: ['libsystem_kernel.dylib+0x1cb70 mach_msg2_trap+8', 'macro+0x1f00'],
  laterStack: null,
};

describe('reportMainThreadHangs', () => {
  afterEach(() => vi.clearAllMocks());

  it('sends each hang the native app held, timed at its start', async () => {
    mocks.invoke.mockResolvedValue([
      HANG,
      { ...HANG, startedAtMs: 9_000, laterStack: ['WebKit+0x10'] },
    ]);
    await reportMainThreadHangs();
    expect(mocks.invoke).toHaveBeenCalledWith('take_main_thread_hangs');
    expect(mocks.track).toHaveBeenCalledTimes(2);
    expect(mocks.track).toHaveBeenNthCalledWith(1, 'native_main_thread_hang', {
      duration_ms: 20_400,
      started_at_ms: 1_000,
      top_frame: 'libsystem_kernel.dylib+0x1cb70 mach_msg2_trap+8',
      stack: 'libsystem_kernel.dylib+0x1cb70 mach_msg2_trap+8\nmacro+0x1f00',
      later_stack: undefined,
    });
    expect(mocks.recordSample).toHaveBeenNthCalledWith(
      2,
      'native.main_thread.hang',
      expect.objectContaining({ later_stack: 'WebKit+0x10' }),
      9_000
    );
  });

  it('sends nothing when the native build lacks the command', async () => {
    mocks.invoke.mockRejectedValue('Command take_main_thread_hangs not found');
    await expect(reportMainThreadHangs()).resolves.toBeUndefined();
    expect(mocks.track).not.toHaveBeenCalled();
  });
});

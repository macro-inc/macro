import { describe, expect, it, vi } from 'vitest';
import type { MainThreadHang } from './generated/native-hangs';
import {
  type HangReportingPorts,
  hangAttributes,
  reportMainThreadHangs,
  startMainThreadHangReporting,
} from './native-hangs';

const HANG: MainThreadHang = {
  startedAtMs: 1_000,
  durationMs: 20_400,
  stack: ['libsystem_kernel.dylib+0x1cb70 mach_msg2_trap+8', 'macro+0x1f00'],
  laterStack: null,
};

/** A native buffer the fake take drains, like `take_main_thread_hangs`. */
function fakeNative(held: MainThreadHang[]) {
  const buffer = [...held];
  const reported: MainThreadHang[] = [];
  let onHang: (() => void) | undefined;
  const stop = vi.fn();
  const publish = (hang: MainThreadHang) => {
    buffer.push(hang);
    onHang?.();
  };
  const ports: HangReportingPorts = {
    listen: async (handler) => {
      onHang = handler;
      return stop;
    },
    take: async () => buffer.splice(0),
    report: (hang) => reported.push(hang),
  };
  return { ports, reported, stop, publish };
}

describe('hangAttributes', () => {
  it('flattens the stacks into lines', () => {
    expect(hangAttributes({ ...HANG, laterStack: ['WebKit+0x10'] })).toEqual({
      duration_ms: 20_400,
      started_at_ms: 1_000,
      top_frame: 'libsystem_kernel.dylib+0x1cb70 mach_msg2_trap+8',
      stack: 'libsystem_kernel.dylib+0x1cb70 mach_msg2_trap+8\nmacro+0x1f00',
      later_stack: 'WebKit+0x10',
    });
  });
});

describe('reportMainThreadHangs', () => {
  it('reports each hang the native app held, in order', async () => {
    const second = { ...HANG, startedAtMs: 9_000 };
    const { ports, reported } = fakeNative([HANG, second]);
    await reportMainThreadHangs(ports);
    expect(reported).toEqual([HANG, second]);
  });

  it('reports nothing when the native build lacks the command', async () => {
    const { ports, reported } = fakeNative([HANG]);
    ports.take = () => Promise.reject('Command not found');
    await expect(reportMainThreadHangs(ports)).resolves.toBeUndefined();
    expect(reported).toEqual([]);
  });
});

describe('startMainThreadHangReporting', () => {
  it('reports held hangs and later ones exactly once', async () => {
    const during = { ...HANG, startedAtMs: 3_000 };
    const later = { ...HANG, startedAtMs: 5_000 };
    const { ports, reported, publish } = fakeNative([HANG]);
    const listen = ports.listen;
    // A hang ends just as the listener is registered, before the first drain.
    ports.listen = async (handler) => {
      const stop = await listen(handler);
      publish(during);
      return stop;
    };
    startMainThreadHangReporting(ports);
    await vi.waitFor(() => expect(reported).toHaveLength(2));
    publish(later);
    await vi.waitFor(() => expect(reported).toHaveLength(3));
    expect(reported).toEqual([HANG, during, later]);
  });

  it('stops listening without draining when disposed first', async () => {
    const { ports, reported, stop } = fakeNative([HANG]);
    const dispose = startMainThreadHangReporting(ports);
    dispose();
    await vi.waitFor(() => expect(stop).toHaveBeenCalled());
    expect(reported).toEqual([]);
  });
});

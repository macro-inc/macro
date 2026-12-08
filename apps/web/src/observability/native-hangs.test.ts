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

function fakePorts(held: MainThreadHang[][]) {
  const calls: string[] = [];
  let onHang: (() => void) | undefined;
  const stop = vi.fn();
  const ports: HangReportingPorts = {
    listen: vi.fn(async (handler) => {
      calls.push('listen');
      onHang = handler;
      return stop;
    }),
    take: vi.fn(async () => {
      calls.push('take');
      return held.shift() ?? [];
    }),
    report: vi.fn(),
  };
  return { ports, calls, stop, fire: () => onHang?.() };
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
  it('reports each hang the native app held', async () => {
    const { ports } = fakePorts([[HANG, { ...HANG, startedAtMs: 9_000 }]]);
    await reportMainThreadHangs(ports);
    expect(ports.report).toHaveBeenCalledTimes(2);
  });

  it('reports nothing when the native build lacks the command', async () => {
    const { ports } = fakePorts([]);
    ports.take = () => Promise.reject('Command not found');
    await expect(reportMainThreadHangs(ports)).resolves.toBeUndefined();
    expect(ports.report).not.toHaveBeenCalled();
  });
});

describe('startMainThreadHangReporting', () => {
  it('listens before draining, then reports each later hang', async () => {
    const later = { ...HANG, startedAtMs: 5_000 };
    const { ports, calls, fire } = fakePorts([[HANG], [later]]);
    startMainThreadHangReporting(ports);
    await vi.waitFor(() => expect(ports.report).toHaveBeenCalledWith(HANG));
    expect(calls).toEqual(['listen', 'take']);
    fire();
    await vi.waitFor(() => expect(ports.report).toHaveBeenCalledWith(later));
  });

  it('stops listening without draining when disposed first', async () => {
    const { ports, stop } = fakePorts([[HANG]]);
    const dispose = startMainThreadHangReporting(ports);
    dispose();
    await vi.waitFor(() => expect(stop).toHaveBeenCalled());
    expect(ports.take).not.toHaveBeenCalled();
  });
});

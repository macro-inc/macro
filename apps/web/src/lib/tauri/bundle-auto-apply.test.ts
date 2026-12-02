import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  consumeBundleAutoApplied,
  createBundleAutoApply,
} from './bundle-auto-apply';
import type { BundleUpdateStatus } from './TauriProvider';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { error: vi.fn() },
}));

function setup(initial?: {
  status?: BundleUpdateStatus['status'];
  blocked?: boolean;
  paused?: boolean;
}) {
  const state = {
    status: { status: initial?.status ?? 'Completed' } as BundleUpdateStatus,
    blocked: initial?.blocked ?? false,
    paused: initial?.paused ?? false,
  };
  const events: string[] = [];
  let finishPrepare: () => void = () => {};
  const deps = {
    status: () => state.status,
    paused: () => state.paused,
    blocked: () => state.blocked,
    prepare: vi.fn(
      () =>
        new Promise<void>((resolve) => {
          events.push('prepare');
          finishPrepare = resolve;
        })
    ),
    markApplying: vi.fn(() => events.push('mark')),
    clearApplying: vi.fn(() => events.push('clear')),
    apply: vi.fn(async () => {
      events.push('apply');
      return true;
    }),
  };
  const autoApply = createBundleAutoApply(deps);
  return {
    state,
    deps,
    events,
    autoApply,
    async prepared() {
      finishPrepare();
      await vi.waitFor(() => expect(deps.prepare).toHaveBeenCalled());
      await new Promise((resolve) => setTimeout(resolve, 0));
    },
  };
}

describe('createBundleAutoApply', () => {
  it('saves, records, then applies a downloaded bundle', async () => {
    const s = setup();
    s.autoApply.attempt();
    await s.prepared();
    expect(s.events).toEqual(['prepare', 'mark', 'apply']);
  });

  it('waits while held, and applies once the hold is gone', async () => {
    const s = setup({ blocked: true });
    s.autoApply.attempt();
    expect(s.deps.prepare).not.toHaveBeenCalled();
    s.state.blocked = false;
    s.autoApply.attempt();
    await s.prepared();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('does nothing without a downloaded bundle or while Restart prepares', () => {
    const idle = setup({ status: 'NoUpdateNeeded' });
    idle.autoApply.attempt();
    const paused = setup({ paused: true });
    paused.autoApply.attempt();
    expect(idle.deps.prepare).not.toHaveBeenCalled();
    expect(paused.deps.prepare).not.toHaveBeenCalled();
  });

  it('gives up when work starts while it saves', async () => {
    const s = setup();
    s.autoApply.attempt();
    s.state.blocked = true;
    await s.prepared();
    expect(s.deps.apply).not.toHaveBeenCalled();
    expect(s.deps.markApplying).not.toHaveBeenCalled();
  });

  it('runs one attempt at a time', async () => {
    const s = setup();
    s.autoApply.attempt();
    s.autoApply.attempt();
    await s.prepared();
    expect(s.deps.prepare).toHaveBeenCalledOnce();
  });

  it('forgets the record when nothing was applied or saving failed', async () => {
    const none = setup();
    none.deps.apply.mockImplementationOnce(async () => {
      none.events.push('apply');
      return false;
    });
    none.autoApply.attempt();
    await none.prepared();
    expect(none.events).toEqual(['prepare', 'mark', 'apply', 'clear']);

    const failing = setup();
    failing.deps.prepare.mockRejectedValueOnce(new Error('blocked'));
    failing.autoApply.attempt();
    await vi.waitFor(() =>
      expect(failing.deps.clearApplying).toHaveBeenCalled()
    );
    expect(failing.deps.apply).not.toHaveBeenCalled();
    // A later attempt can try again.
    failing.autoApply.attempt();
    await failing.prepared();
    expect(failing.deps.apply).toHaveBeenCalledOnce();
  });
});

describe('consumeBundleAutoApplied', () => {
  afterEach(() => sessionStorage.clear());

  it('is true once, for the reload this page started onto the new bundle', () => {
    sessionStorage.setItem('macro-bundle-auto-applied', '100');
    expect(consumeBundleAutoApplied(true)).toBe(true);
    expect(consumeBundleAutoApplied(true)).toBe(false);
  });

  it('is false for a reload that did not land on the new bundle', () => {
    sessionStorage.setItem('macro-bundle-auto-applied', '100');
    expect(consumeBundleAutoApplied(false)).toBe(false);
    expect(sessionStorage.getItem('macro-bundle-auto-applied')).toBeNull();
  });

  it('is false for an update applied at launch or by Settings', () => {
    expect(consumeBundleAutoApplied(true)).toBe(false);
  });
});

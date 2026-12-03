import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  BUNDLE_APPLY_IDLE_MS,
  BUNDLE_APPLY_PREPARE_TIMEOUT_MS,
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
  background?: boolean;
  awaitingFocus?: boolean;
  idleMs?: number;
  pressIdleMs?: number;
}) {
  const state = {
    status: { status: initial?.status ?? 'Completed' } as BundleUpdateStatus,
    blocked: initial?.blocked ?? false,
    paused: initial?.paused ?? false,
    // By default the window is in the background, where a bundle applies.
    background: initial?.background ?? true,
    awaitingFocus: initial?.awaitingFocus ?? false,
    idleMs: initial?.idleMs ?? 0,
    pressIdleMs: initial?.pressIdleMs ?? 0,
  };
  const scheduled: { ms: number; callback: () => void }[] = [];
  const events: string[] = [];
  let finishPrepare: () => void = () => {};
  const deps = {
    status: () => state.status,
    paused: () => state.paused,
    blocked: () => state.blocked,
    background: () => state.background,
    awaitingFocus: () => state.awaitingFocus,
    idleMs: () => state.idleMs,
    pressIdleMs: () => state.pressIdleMs,
    schedule: vi.fn((ms: number, callback: () => void) => {
      scheduled.push({ ms, callback });
    }),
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
    scheduled,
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

  it('waits for a minute without input in a window in front', async () => {
    const s = setup({ background: false, idleMs: 20_000 });
    s.autoApply.attempt();
    s.autoApply.attempt();
    expect(s.deps.prepare).not.toHaveBeenCalled();
    // One wait, for the rest of the idle minute.
    expect(s.scheduled).toHaveLength(1);
    expect(s.scheduled[0].ms).toBe(BUNDLE_APPLY_IDLE_MS - 20_000);
    // Input came in meanwhile: wait again.
    s.state.idleMs = 30_000;
    s.scheduled[0].callback();
    expect(s.deps.prepare).not.toHaveBeenCalled();
    expect(s.scheduled[1].ms).toBe(BUNDLE_APPLY_IDLE_MS - 30_000);
    s.state.idleMs = BUNDLE_APPLY_IDLE_MS;
    s.scheduled[1].callback();
    await s.prepared();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('applies at once when the window goes to the background', async () => {
    const s = setup({ background: false });
    s.autoApply.attempt();
    s.state.background = true;
    s.autoApply.attempt();
    await s.prepared();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('gives up when the person comes back while it saves, then waits for idle', async () => {
    const s = setup();
    s.autoApply.attempt();
    s.state.background = false;
    await s.prepared();
    expect(s.deps.apply).not.toHaveBeenCalled();
    // The save's timeout, then the wait for an idle minute.
    const idleWait = s.scheduled.at(-1);
    expect(idleWait?.ms).toBe(BUNDLE_APPLY_IDLE_MS);
    s.state.idleMs = BUNDLE_APPLY_IDLE_MS;
    idleWait?.callback();
    await s.prepared();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('saves again when the person edits while it saves', async () => {
    const s = setup({ pressIdleMs: 5_000 });
    s.autoApply.attempt();
    // Typed, then went back to the background before saving finished.
    s.state.pressIdleMs = 1_000;
    await s.prepared();
    expect(s.deps.apply).not.toHaveBeenCalled();
    // The next attempt saves the edit before it applies.
    await s.prepared();
    expect(s.deps.prepare).toHaveBeenCalledTimes(2);
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('applies after a pointer only passed over the window while it saved', async () => {
    const s = setup({ idleMs: 5_000, pressIdleMs: 5_000 });
    s.autoApply.attempt();
    s.state.idleMs = 0;
    await s.prepared();
    expect(s.deps.prepare).toHaveBeenCalledOnce();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('waits for focus after a press opened something of its own', async () => {
    const s = setup({
      background: false,
      awaitingFocus: true,
      idleMs: 2 * BUNDLE_APPLY_IDLE_MS,
    });
    s.autoApply.attempt();
    expect(s.deps.prepare).not.toHaveBeenCalled();
    expect(s.scheduled).toHaveLength(0);
    // Focus came back, and the person has been idle.
    s.state.awaitingFocus = false;
    s.autoApply.attempt();
    await s.prepared();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('gives up when saving takes too long, and tries again later', async () => {
    const s = setup();
    s.autoApply.attempt();
    const timeout = s.scheduled.find(
      (entry) => entry.ms === BUNDLE_APPLY_PREPARE_TIMEOUT_MS
    );
    timeout?.callback();
    await vi.waitFor(() => expect(s.deps.clearApplying).toHaveBeenCalled());
    expect(s.deps.apply).not.toHaveBeenCalled();
    s.autoApply.attempt();
    await s.prepared();
    expect(s.deps.apply).toHaveBeenCalledOnce();
  });

  it('reverts a withdrawn bundle without announcing it', async () => {
    const s = setup({ status: 'ClearRequired' });
    s.autoApply.attempt();
    await s.prepared();
    expect(s.events).toEqual(['prepare', 'apply']);
  });

  it('holds still apply in the background', () => {
    const s = setup({ blocked: true });
    s.autoApply.attempt();
    expect(s.deps.prepare).not.toHaveBeenCalled();
    expect(s.scheduled).toHaveLength(0);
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

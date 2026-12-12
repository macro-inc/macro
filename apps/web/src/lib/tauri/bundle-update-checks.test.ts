import type { BundleCheck } from '@app/observability/native-bundle-check';
import { describe, expect, it, vi } from 'vitest';
import {
  BUNDLE_CHECK_INTERVAL_MS,
  BUNDLE_CHECK_TICK_MS,
  BUNDLE_RETURN_CHECK_GAP_MS,
  createBundleUpdateChecks,
} from './bundle-update-checks';
import type { BundleUpdateStatus } from './TauriProvider';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@app/observability/native-bundle-check', () => ({
  reportBundleCheck: vi.fn(),
}));

const MINUTE = 60_000;

/**
 * A page whose updater answers each requested check with `answer`, as the
 * native updater does: a checking status, then the result.
 */
function page(options?: { paused?: boolean }) {
  let now = 1_800_000_000_000;
  let status: BundleUpdateStatus = { status: 'Idle' };
  let online = true;
  const reports: BundleCheck[] = [];
  const startCheck = vi.fn(async () => {});
  const checks = createBundleUpdateChecks({
    now: () => now,
    status: () => status,
    paused: () => options?.paused ?? false,
    online: () => online,
    startCheck,
    report: (check) => reports.push(check),
  });
  function receive(next: BundleUpdateStatus) {
    status = next;
    checks.observe(next);
  }
  /** Lets `ms` pass awake, ticking as the page's interval does. */
  function pass(ms: number) {
    for (let elapsed = 0; elapsed < ms; elapsed += BUNDLE_CHECK_TICK_MS) {
      now += BUNDLE_CHECK_TICK_MS;
      checks.tick();
    }
  }
  /** The computer sleeps for `ms`; the next tick runs as it wakes. */
  function sleep(ms: number) {
    now += ms;
    checks.tick();
  }
  function wait(ms: number) {
    now += ms;
  }
  function setOnline(next: boolean) {
    online = next;
  }
  /** The native updater runs the check it was asked for, or its own. */
  function runCheck(result: BundleUpdateStatus, took = 500) {
    receive({ status: 'CheckingForUpdate' });
    now += took;
    receive(result);
  }
  return {
    checks,
    startCheck,
    reports,
    receive,
    pass,
    sleep,
    wait,
    setOnline,
    runCheck,
  };
}

/** A page whose updater ran its startup check, which found nothing. */
function startedPage(options?: { paused?: boolean }) {
  const p = page(options);
  p.runCheck({ status: 'NoUpdateNeeded' });
  p.reports.length = 0;
  return p;
}

describe('scheduling', () => {
  it('checks again once the interval has passed', () => {
    const p = startedPage();
    p.pass(BUNDLE_CHECK_INTERVAL_MS - BUNDLE_CHECK_TICK_MS);
    expect(p.startCheck).not.toHaveBeenCalled();
    p.pass(BUNDLE_CHECK_TICK_MS);
    expect(p.startCheck).toHaveBeenCalledOnce();
  });

  it('checks a tick after waking once the return gap has passed', () => {
    const p = startedPage();
    p.sleep(2 * 60 * MINUTE);
    // The network may not be back yet as the computer wakes.
    expect(p.startCheck).not.toHaveBeenCalled();
    p.pass(BUNDLE_CHECK_TICK_MS);
    expect(p.startCheck).toHaveBeenCalledOnce();
    p.runCheck({ status: 'NoUpdateNeeded' });
    expect(p.reports[0]?.trigger).toBe('wake');
  });

  it('holds the wake check until the computer is online', () => {
    const p = startedPage();
    p.setOnline(false);
    p.sleep(2 * 60 * MINUTE);
    p.pass(5 * MINUTE);
    p.checks.focus();
    expect(p.startCheck).not.toHaveBeenCalled();
    p.setOnline(true);
    p.pass(BUNDLE_CHECK_TICK_MS);
    expect(p.startCheck).toHaveBeenCalledOnce();
    p.runCheck({ status: 'NoUpdateNeeded' });
    expect(p.reports[0]?.trigger).toBe('wake');
  });

  it('leaves the check to the wake tick when the window returns on waking', () => {
    const p = startedPage();
    p.sleep(2 * 60 * MINUTE);
    p.checks.focus();
    expect(p.startCheck).not.toHaveBeenCalled();
    p.pass(BUNDLE_CHECK_TICK_MS);
    p.checks.focus();
    expect(p.startCheck).toHaveBeenCalledOnce();
  });

  it('holds the timer check while offline', () => {
    const p = startedPage();
    p.setOnline(false);
    p.pass(BUNDLE_CHECK_INTERVAL_MS + 5 * MINUTE);
    expect(p.startCheck).not.toHaveBeenCalled();
    p.setOnline(true);
    p.pass(BUNDLE_CHECK_TICK_MS);
    expect(p.startCheck).toHaveBeenCalledOnce();
  });

  it('counts time asleep toward the interval', () => {
    const p = startedPage();
    p.pass(5 * MINUTE);
    // Asleep for less than the return gap; awake the interval would be far off.
    p.sleep(BUNDLE_CHECK_INTERVAL_MS);
    p.pass(BUNDLE_CHECK_TICK_MS);
    expect(p.startCheck).toHaveBeenCalledOnce();
  });

  it('checks when the window returns, but not twice within the gap', () => {
    const p = startedPage();
    p.wait(BUNDLE_RETURN_CHECK_GAP_MS - MINUTE);
    p.checks.focus();
    expect(p.startCheck).not.toHaveBeenCalled();
    p.wait(MINUTE);
    p.checks.focus();
    p.checks.focus();
    expect(p.startCheck).toHaveBeenCalledOnce();
    p.runCheck({ status: 'NoUpdateNeeded' });
    expect(p.reports[0]?.trigger).toBe('focus');
  });

  it('leaves a downloaded update waiting and a running check alone', () => {
    const p = startedPage();
    p.receive({ status: 'Completed' });
    p.wait(BUNDLE_CHECK_INTERVAL_MS);
    p.checks.focus();
    p.receive({ status: 'Downloading', data: { progress: 10 } });
    p.checks.focus();
    expect(p.startCheck).not.toHaveBeenCalled();
  });

  it('waits while Restart to update prepares', () => {
    const p = startedPage({ paused: true });
    p.wait(BUNDLE_CHECK_INTERVAL_MS);
    p.checks.focus();
    expect(p.startCheck).not.toHaveBeenCalled();
  });

  it('schedules nothing where the updater never checks by itself', () => {
    const p = page();
    p.wait(BUNDLE_CHECK_INTERVAL_MS);
    p.checks.focus();
    p.pass(BUNDLE_CHECK_INTERVAL_MS);
    expect(p.startCheck).not.toHaveBeenCalled();
    // A check by hand (Settings) shows the updater checks here.
    p.runCheck({ status: 'NoUpdateNeeded' });
    p.wait(BUNDLE_RETURN_CHECK_GAP_MS);
    p.checks.focus();
    expect(p.startCheck).toHaveBeenCalledOnce();
  });

  it('treats a clock set back as due', () => {
    const p = startedPage();
    p.wait(-60 * MINUTE);
    p.checks.focus();
    expect(p.startCheck).toHaveBeenCalledOnce();
  });
});

describe('reports', () => {
  it('reports the startup check, then later checks by trigger', () => {
    const p = page();
    p.runCheck({ status: 'NoUpdateNeeded' }, 800);
    expect(p.reports).toEqual([
      expect.objectContaining({
        trigger: 'startup',
        outcome: 'up_to_date',
        downloaded: false,
        partial: false,
      }),
    ]);
    expect(p.reports[0].endedAtMs - p.reports[0].startedAtMs).toBe(800);
    // A check this page didn't ask for (Settings, Restart staging).
    p.runCheck({ status: 'Error', data: { message: 'offline' } });
    expect(p.reports[1]).toMatchObject({ trigger: 'other', outcome: 'failed' });
  });

  it('marks a downloaded update and a check first seen mid-way', () => {
    const p = page();
    p.receive({ status: 'Downloading', data: { progress: 40 } });
    p.receive({ status: 'Unzipping', data: { progress: 90 } });
    p.receive({ status: 'Completed' });
    expect(p.reports).toEqual([
      expect.objectContaining({
        trigger: 'startup',
        outcome: 'update_ready',
        downloaded: true,
        partial: true,
      }),
    ]);
  });

  it('reports a saved bundle the check reused without downloading', () => {
    const p = startedPage();
    p.pass(BUNDLE_CHECK_INTERVAL_MS);
    p.runCheck({ status: 'Completed' });
    expect(p.reports).toEqual([
      expect.objectContaining({
        trigger: 'timer',
        outcome: 'update_ready',
        downloaded: false,
      }),
    ]);
  });

  it('reports a check the updater refused to start', async () => {
    const p = startedPage();
    p.startCheck.mockRejectedValueOnce(new Error('busy'));
    p.wait(BUNDLE_RETURN_CHECK_GAP_MS);
    p.checks.focus();
    await vi.waitFor(() => expect(p.reports).toHaveLength(1));
    expect(p.reports[0]).toMatchObject({ trigger: 'focus', outcome: 'failed' });
  });

  it('reports a refused request once when a check took it', async () => {
    const p = startedPage();
    let refuse: (error: Error) => void = () => {};
    p.startCheck.mockImplementationOnce(
      () => new Promise<void>((_, reject) => (refuse = reject))
    );
    p.wait(BUNDLE_RETURN_CHECK_GAP_MS);
    p.checks.focus();
    // The updater starts a check before the request's answer comes back.
    p.runCheck({ status: 'NoUpdateNeeded' });
    refuse(new Error('busy'));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(p.reports).toEqual([
      expect.objectContaining({ trigger: 'focus', outcome: 'up_to_date' }),
    ]);
  });

  it('reports nothing for a check that ended before the page listened', () => {
    const p = page();
    p.receive({ status: 'NoUpdateNeeded' });
    expect(p.reports).toEqual([]);
    p.wait(BUNDLE_RETURN_CHECK_GAP_MS);
    p.checks.focus();
    expect(p.startCheck).toHaveBeenCalledOnce();
  });
});

import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  hasAutomaticReloadHolds,
  isEditingText,
  onAutomaticReloadHoldsReleased,
} from '@core/util/reloadForNewerBuild';
import MacroLogo from '@icon/macro-logo.svg';
import { Telemetry } from '@macro-inc/observability';
import { invoke } from '@tauri-apps/api/core';
import { onCleanup } from 'solid-js';
import type { BundleUpdateStatus } from './TauriProvider';

/**
 * Set just before this page applies a downloaded bundle, so the document the
 * reload opens can say why the app reloaded. Holds the bundle build the
 * reload left.
 */
const APPLIED_KEY = 'macro-bundle-auto-applied';

/** How long without input before a bundle applies in a window in front. */
export const BUNDLE_APPLY_IDLE_MS = 60_000;

export type BundleAutoApplyDeps = {
  status: () => BundleUpdateStatus;
  /** Restart to update is preparing; it keeps the bundle for the next launch. */
  paused: () => boolean;
  /** Something a reload would cut off or lose is in progress. */
  blocked: () => boolean;
  /** The window is hidden or not focused. */
  background: () => boolean;
  /** How long since the person's last input. */
  idleMs: () => number;
  /** Runs `callback` once after `ms`. */
  schedule: (ms: number, callback: () => void) => void;
  /** Saves open editors and local query persistence; rejects when blocked. */
  prepare: () => Promise<void>;
  /** Records that this page applied the bundle, for the next document. */
  markApplying: () => void;
  clearApplying: () => void;
  /** Applies the downloaded bundle; false when there was none to apply. */
  apply: () => Promise<boolean>;
};

/**
 * Applies a downloaded web bundle by itself when the person won't be
 * interrupted, and a reload loses nothing. The window must be in the
 * background (hidden or not focused) or have had no input for
 * `BUNDLE_APPLY_IDLE_MS`; and no reload hold may be set, no text be being
 * written, and Restart to update not be preparing. `attempt` is called
 * whenever one of those may have changed; an attempt held back only by recent
 * input tries again once the window has been idle long enough.
 */
export function createBundleAutoApply(deps: BundleAutoApplyDeps) {
  let applying = false;
  let idleWaitScheduled = false;

  function safe(): boolean {
    return (
      deps.status().status === 'Completed' && !deps.paused() && !deps.blocked()
    );
  }

  function unnoticed(): boolean {
    return deps.background() || deps.idleMs() >= BUNDLE_APPLY_IDLE_MS;
  }

  function ready(): boolean {
    return safe() && unnoticed();
  }

  /** Tries again once the window could have been idle long enough. */
  function waitForIdle() {
    if (idleWaitScheduled) return;
    idleWaitScheduled = true;
    deps.schedule(Math.max(0, BUNDLE_APPLY_IDLE_MS - deps.idleMs()), () => {
      idleWaitScheduled = false;
      attempt();
    });
  }

  async function run() {
    applying = true;
    try {
      await deps.prepare();
      // Saving takes a moment, in which work a reload would lose can start.
      if (!ready()) return;
      deps.markApplying();
      if (!(await deps.apply())) deps.clearApplying();
    } catch (error) {
      deps.clearApplying();
      Telemetry.error(error, { surface: 'bundle-update' });
    } finally {
      applying = false;
    }
  }

  function attempt() {
    if (applying || !safe()) return;
    if (!unnoticed()) return waitForIdle();
    fireAndForget(run(), 'bundle-update');
  }

  return { attempt };
}

function blocked(): boolean {
  return hasAutomaticReloadHolds() || isEditingText();
}

function markApplying() {
  const build = document
    .querySelector<HTMLMetaElement>('meta[name="macro-bundle-build"]')
    ?.getAttribute('content');
  try {
    sessionStorage.setItem(APPLIED_KEY, build ?? '');
  } catch {
    // Without storage the reload happens without its explanation.
  }
}

function clearApplying() {
  try {
    sessionStorage.removeItem(APPLIED_KEY);
  } catch {
    // Nothing was stored.
  }
}

/**
 * Whether this document is the reload a page applying a bundle by itself
 * started. Read once, when the updater acknowledges the reload landed on the
 * new bundle (`landed`).
 */
export function consumeBundleAutoApplied(landed: boolean): boolean {
  let applied: string | null = null;
  try {
    applied = sessionStorage.getItem(APPLIED_KEY);
    sessionStorage.removeItem(APPLIED_KEY);
  } catch {
    return false;
  }
  return landed && applied !== null;
}

/** Tells the person why the app just reloaded. */
export function showBundleAppliedToast() {
  toast.custom({
    title: t('nav.updateApplied'),
    icon: MacroLogo,
    color: 'var(--color-accent)',
  });
}

/**
 * Applies downloaded web bundles by itself in the desktop app (see
 * `createBundleAutoApply`). Tries when a bundle finishes downloading, when the
 * last reload hold is released, when focus leaves a text field or the window,
 * when the window is hidden, and once input has stopped for
 * `BUNDLE_APPLY_IDLE_MS`. Returns the status observer for the provider.
 */
export function useDesktopBundleAutoApply(options: {
  status: () => BundleUpdateStatus;
  paused: () => boolean;
  prepare: () => Promise<void>;
}): (status: BundleUpdateStatus) => void {
  let lastInputAt = Date.now();
  const timers = new Set<ReturnType<typeof setTimeout>>();
  const autoApply = createBundleAutoApply({
    ...options,
    blocked,
    background: () => document.hidden || !document.hasFocus(),
    idleMs: () => Date.now() - lastInputAt,
    schedule: (ms, callback) => {
      const timer = setTimeout(() => {
        timers.delete(timer);
        callback();
      }, ms);
      timers.add(timer);
    },
    markApplying,
    clearApplying,
    apply: () => invoke<boolean>('perform_update'),
  });
  const input = () => {
    lastInputAt = Date.now();
  };
  // After the event, so focus has moved to wherever it is going.
  const later = () => setTimeout(autoApply.attempt, 0);
  const stopHolds = onAutomaticReloadHoldsReleased(autoApply.attempt);
  const inputEvents = ['pointerdown', 'pointermove', 'keydown', 'wheel'];
  for (const type of inputEvents)
    window.addEventListener(type, input, { capture: true, passive: true });
  document.addEventListener('focusout', later);
  document.addEventListener('visibilitychange', later);
  window.addEventListener('blur', later);
  onCleanup(() => {
    stopHolds();
    for (const timer of timers) clearTimeout(timer);
    for (const type of inputEvents)
      window.removeEventListener(type, input, { capture: true });
    document.removeEventListener('focusout', later);
    document.removeEventListener('visibilitychange', later);
    window.removeEventListener('blur', later);
  });
  return (status) => {
    if (status.status === 'Completed') autoApply.attempt();
  };
}

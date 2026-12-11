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
import { onCleanup } from 'solid-js';
import { performBundleUpdate } from './perform-bundle-update';
import type { BundleUpdateStatus } from './TauriProvider';

/**
 * Set just before this page applies a downloaded bundle, so the document the
 * reload opens can say why the app reloaded. Holds the bundle build the
 * reload left.
 */
const APPLIED_KEY = 'macro-bundle-auto-applied';

/** How long without input before a bundle applies in a window in front. */
export const BUNDLE_APPLY_IDLE_MS = 60_000;
/**
 * A window that loses focus this soon after a click or key press in it most
 * likely opened something of its own (a file chooser, a save panel), so it
 * doesn't count as being in the background until focus comes back.
 */
export const BUNDLE_APPLY_PRESS_BLUR_MS = 1_500;
/** How long the saves before a reload may take, as for Restart to update. */
export const BUNDLE_APPLY_PREPARE_TIMEOUT_MS = 15_000;

export type BundleAutoApplyDeps = {
  status: () => BundleUpdateStatus;
  /** Restart to update is preparing; it keeps the bundle for the next launch. */
  paused: () => boolean;
  /** Something a reload would cut off or lose is in progress. */
  blocked: () => boolean;
  /**
   * The window is hidden, or lost focus to another app: not right after a
   * press in it, which may have opened a dialog of its own.
   */
  background: () => boolean;
  /**
   * The window lost focus right after a press in it, maybe to a dialog it
   * opened; nothing applies until focus comes back or the window is hidden.
   */
  awaitingFocus: () => boolean;
  /** How long since the person's last input. */
  idleMs: () => number;
  /**
   * How long since the person's last click or key press: what can edit.
   * A pointer passing over the window can't, and reaches it in the
   * background too.
   */
  pressIdleMs: () => number;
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
    return pending(deps.status()) && !deps.paused() && !deps.blocked();
  }

  function unnoticed(): boolean {
    if (deps.background()) return true;
    return !deps.awaitingFocus() && deps.idleMs() >= BUNDLE_APPLY_IDLE_MS;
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

  function prepareInTime(): Promise<void> {
    return Promise.race([
      deps.prepare(),
      new Promise<never>((_, reject) =>
        deps.schedule(BUNDLE_APPLY_PREPARE_TIMEOUT_MS, () =>
          reject(new Error('Saving before a bundle update timed out'))
        )
      ),
    ]);
  }

  async function run() {
    applying = true;
    let cameBack = false;
    // Time since a press only grows without one, so less of it after saving
    // means the person clicked or typed meanwhile.
    const pressIdleBefore = deps.pressIdleMs();
    try {
      await prepareInTime();
      // Saving takes a moment, in which the person can come back, start
      // work a reload would lose, or edit what was just saved. Edits made
      // since the saves started need saving again, so the next attempt
      // starts over.
      if (!ready() || deps.pressIdleMs() < pressIdleBefore) {
        cameBack = safe();
        return;
      }
      // A withdrawn bundle reverts to the embedded one; that reload isn't
      // an update to announce.
      if (deps.status().status === 'Completed') deps.markApplying();
      if (!(await deps.apply())) deps.clearApplying();
    } catch (error) {
      deps.clearApplying();
      // Work that started while saving refuses the save, as intended.
      if (!deps.blocked()) Telemetry.error(error, { surface: 'bundle-update' });
    } finally {
      applying = false;
      // Wait for the next quiet moment instead of the next event.
      if (cameBack) attempt();
    }
  }

  function attempt() {
    if (applying || !safe()) return;
    if (!unnoticed()) {
      // A dialog of its own may be open: focus coming back tries again.
      if (!deps.awaitingFocus()) waitForIdle();
      return;
    }
    fireAndForget(run(), 'bundle-update');
  }

  return { attempt };
}

/**
 * A downloaded bundle, or a withdrawn one the updater must revert to the
 * embedded bundle (`apply_update` does both).
 */
function pending(status: BundleUpdateStatus): boolean {
  return status.status === 'Completed' || status.status === 'ClearRequired';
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
 * when text in a field changes, when the window is hidden, and once input has stopped for
 * `BUNDLE_APPLY_IDLE_MS`. Returns the status observer for the provider.
 */
export function useDesktopBundleAutoApply(options: {
  status: () => BundleUpdateStatus;
  paused: () => boolean;
  prepare: () => Promise<void>;
}): (status: BundleUpdateStatus) => void {
  let lastInputAt = Date.now();
  let lastPressAt = 0;
  // The window lost focus right after a press in it.
  let blurredByPress = false;
  const timers = new Set<ReturnType<typeof setTimeout>>();
  const unfocused = () => !document.hasFocus();
  const autoApply = createBundleAutoApply({
    ...options,
    blocked,
    background: () => document.hidden || (unfocused() && !blurredByPress),
    awaitingFocus: () => !document.hidden && unfocused() && blurredByPress,
    idleMs: () => Date.now() - lastInputAt,
    pressIdleMs: () => Date.now() - lastPressAt,
    schedule: (ms, callback) => {
      const timer = setTimeout(() => {
        timers.delete(timer);
        callback();
      }, ms);
      timers.add(timer);
    },
    markApplying,
    clearApplying,
    apply: () => performBundleUpdate('auto_apply'),
  });
  const input = (event: Event) => {
    lastInputAt = Date.now();
    if (event.type === 'pointerdown' || event.type === 'keydown')
      lastPressAt = lastInputAt;
  };
  // After the event, so focus has moved to wherever it is going.
  const later = () => setTimeout(autoApply.attempt, 0);
  const blur = () => {
    blurredByPress = Date.now() - lastPressAt < BUNDLE_APPLY_PRESS_BLUR_MS;
    later();
  };
  const focus = () => {
    blurredByPress = false;
    later();
  };
  const stopHolds = onAutomaticReloadHoldsReleased(autoApply.attempt);
  const inputEvents = ['pointerdown', 'pointermove', 'keydown', 'wheel'];
  for (const type of inputEvents)
    window.addEventListener(type, input, { capture: true, passive: true });
  document.addEventListener('focusout', later);
  // Text typed in a field holds the bundle back; clearing the field in place
  // moves no focus, so the edit itself tries again.
  document.addEventListener('input', later, { capture: true });
  document.addEventListener('visibilitychange', later);
  window.addEventListener('blur', blur);
  window.addEventListener('focus', focus);
  onCleanup(() => {
    stopHolds();
    for (const timer of timers) clearTimeout(timer);
    for (const type of inputEvents)
      window.removeEventListener(type, input, { capture: true });
    document.removeEventListener('focusout', later);
    document.removeEventListener('input', later, { capture: true });
    document.removeEventListener('visibilitychange', later);
    window.removeEventListener('blur', blur);
    window.removeEventListener('focus', focus);
  });
  return (status) => {
    if (pending(status)) autoApply.attempt();
  };
}

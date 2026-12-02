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

export type BundleAutoApplyDeps = {
  status: () => BundleUpdateStatus;
  /** Restart to update is preparing; it keeps the bundle for the next launch. */
  paused: () => boolean;
  /** Something a reload would cut off or lose is in progress. */
  blocked: () => boolean;
  /** Saves open editors and local query persistence; rejects when blocked. */
  prepare: () => Promise<void>;
  /** Records that this page applied the bundle, for the next document. */
  markApplying: () => void;
  clearApplying: () => void;
  /** Applies the downloaded bundle; false when there was none to apply. */
  apply: () => Promise<boolean>;
};

/**
 * Applies a downloaded web bundle by itself once a reload loses nothing: no
 * reload hold is set, no text is being written, and Restart to update isn't
 * preparing. `attempt` is called whenever one of those may have changed; a
 * blocked attempt waits for the next.
 */
export function createBundleAutoApply(deps: BundleAutoApplyDeps) {
  let applying = false;

  function ready(): boolean {
    return (
      deps.status().status === 'Completed' && !deps.paused() && !deps.blocked()
    );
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
    if (applying || !ready()) return;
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
    title: t('nav.updateAppliedTitle'),
    icon: MacroLogo,
    color: 'var(--color-accent)',
    content: () => (
      <div class="text-xs text-ink-extra-muted">
        {t('nav.updateAppliedDescription')}
      </div>
    ),
  });
}

/**
 * Applies downloaded web bundles by itself in the desktop app (see
 * `createBundleAutoApply`). Tries when a bundle finishes downloading, when the
 * last reload hold is released, when focus leaves a text field, and when the
 * window is hidden. Returns the status observer for the provider.
 */
export function useDesktopBundleAutoApply(options: {
  status: () => BundleUpdateStatus;
  paused: () => boolean;
  prepare: () => Promise<void>;
}): (status: BundleUpdateStatus) => void {
  const autoApply = createBundleAutoApply({
    ...options,
    blocked,
    markApplying,
    clearApplying,
    apply: () => invoke<boolean>('perform_update'),
  });
  // After the event, so focus has moved to wherever it is going.
  const later = () => setTimeout(autoApply.attempt, 0);
  const stopHolds = onAutomaticReloadHoldsReleased(autoApply.attempt);
  document.addEventListener('focusout', later);
  document.addEventListener('visibilitychange', later);
  onCleanup(() => {
    stopHolds();
    document.removeEventListener('focusout', later);
    document.removeEventListener('visibilitychange', later);
  });
  return (status) => {
    if (status.status === 'Completed') autoApply.attempt();
  };
}

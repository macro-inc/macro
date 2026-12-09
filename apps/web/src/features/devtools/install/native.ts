import { registerDevtoolsSource } from '@app/lib/devtools';
import { NATIVE_SOURCE } from '@app/lib/devtools/tauri-ipc-tap';
import { invoke } from '@app/lib/tauri/invoke';
import { LOADED_BUNDLE_BUILD } from '@app/lib/tauri/loaded-bundle-build';
import { installedNativeBuild } from '@app/lib/tauri/native-build';
import { createTauriNotificationInterface } from '@app/lib/tauri/notification';
import { createPushApi } from '@app/lib/tauri/push-api';
import type { BundleUpdateStatus } from '@app/lib/tauri/TauriProvider';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { isMobileWidth } from '@core/mobile/mobileWidth';
import { getNativeMobilePlatform, isTauri } from '@core/util/platform';
import { withinBudget } from '@core/util/within-budget';
import { type as osType } from '@tauri-apps/plugin-os';
import { ResultAsync } from 'neverthrow';
import type { NativeSnapshot } from '../core/native';

/**
 * A native read gives up after this long. A devtools page in another window
 * waits 5 seconds for the whole snapshot.
 */
const READ_TIMEOUT_MS = 1_000;

/** IPC calls come in bursts, such as one for each cache read on desktop. */
const BUFFERED_EVENTS = 2_000;

/** What `read` answers, or `null` when it fails or takes too long. */
async function answered<Answer>(
  read: () => Promise<Answer>
): Promise<Answer | null> {
  // `async`, so a read that throws before its first `await` is a rejection.
  const bounded = async () => withinBudget(read(), READ_TIMEOUT_MS);
  const result = await ResultAsync.fromPromise(bounded(), (error) => error);
  return result.unwrapOr(undefined) ?? null;
}

/** The safe-area insets that the app's layout uses, in CSS pixels. */
function safeAreaInsets(): NativeSnapshot['safeArea'] {
  // `--safe-*` are `max(env(...), ...)` expressions. Only a length property
  // of an element resolves them to pixels.
  const probe = document.createElement('div');
  probe.style.cssText =
    'position:fixed;visibility:hidden;pointer-events:none;padding:var(--safe-top,0px) var(--safe-right,0px) var(--safe-bottom,0px) var(--safe-left,0px)';
  document.body.append(probe);
  const style = getComputedStyle(probe);
  const insets = {
    top: Number.parseFloat(style.paddingTop) || 0,
    right: Number.parseFloat(style.paddingRight) || 0,
    bottom: Number.parseFloat(style.paddingBottom) || 0,
    left: Number.parseFloat(style.paddingLeft) || 0,
  };
  probe.remove();
  return insets;
}

/** What the system says about notifications, as each platform's own check reads it. */
async function notificationPermission(
  mobile: ReturnType<typeof getNativeMobilePlatform>
): Promise<string> {
  if (mobile) {
    const { status, provisional } =
      await createPushApi(mobile).checkPermissions();
    return provisional ? `${status} (provisional)` : status;
  }
  // Nothing here turns notifications off: this only reads the permission.
  const desktop = createTauriNotificationInterface(async () => {});
  return desktop.getCurrentPermission();
}

async function snapshot(): Promise<NativeSnapshot> {
  const mobile = getNativeMobilePlatform();
  // These reads are IPC calls too, so they show in the tab's list.
  const [nativeBuild, bundleUpdate, permission] = await Promise.all([
    answered(installedNativeBuild),
    answered(() => invoke<BundleUpdateStatus>('get_bundle_update_status')),
    answered(() => notificationPermission(mobile)),
  ]);
  return {
    platform: mobile ?? 'desktop',
    os: osType(),
    nativeBuild: typeof nativeBuild === 'number' ? nativeBuild : null,
    webVersion: import.meta.env.__APP_VERSION__ ?? null,
    bundleBuild: LOADED_BUNDLE_BUILD ?? null,
    bundleUpdate: bundleUpdate?.status ?? null,
    sizeClass:
      document.documentElement.dataset.nativeHorizontalSizeClass ?? null,
    mobileWidth: isMobileWidth(),
    touchDevice: isTouchDevice(),
    viewport: { width: window.innerWidth, height: window.innerHeight },
    safeArea: safeAreaInsets(),
    online: navigator.onLine,
    notificationPermission: permission,
  };
}

/** Reports the native side of the desktop and mobile apps. Does nothing in a browser. */
export default function install(): () => void {
  if (!isTauri()) return () => {};

  return registerDevtoolsSource({
    id: NATIVE_SOURCE,
    title: 'Native',
    snapshot,
    bufferSize: BUFFERED_EVENTS,
  });
}

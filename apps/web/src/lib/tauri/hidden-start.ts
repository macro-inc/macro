import { isNativeIosCallKitEnabled } from '@channel/Call/native-call-platform';
import { fireAndForget } from '@core/util/fireAndForget';
import { isPlatform } from '@core/util/platform';
import { addPluginListener } from '@tauri-apps/api/core';
import { holdNavigation } from './held-navigation';
import { invoke } from './invoke';
import { LOADED_BUNDLE_BUILD } from './loaded-bundle-build';

const SURFACE = 'hidden-start';

/** What let a page that started hidden boot: the person opened the app, or answered a call on the lock screen. */
export type HiddenStartWake = 'shown' | 'call-answered';

/** A start held while hidden; times are `performance.now()` milliseconds. */
export type HiddenStart = {
  wake: HiddenStartWake;
  startedAt: number;
  wokeAt: number;
};

/** The native CallKit answer; `nativeMedia` means Swift joined the call itself. */
export type CallAnswer = { nativeMedia?: boolean };

type Unwatch = () => Promise<void>;

export type HiddenStartEnvironment = {
  document: Pick<
    Document,
    'visibilityState' | 'addEventListener' | 'removeEventListener'
  >;
  window: Pick<Window, 'addEventListener' | 'removeEventListener'>;
  /** Calls `onAnswer` when a native incoming call is answered. */
  watchCallAnswered?: (
    onAnswer: (answer: CallAnswer) => void
  ) => Promise<Unwatch>;
  /** Does what the booted app would do at once, before boot is held. */
  onHold?: () => void;
  now: () => number;
};

/**
 * Holds the iOS app's boot while its page is hidden.
 *
 * iOS reloads a WebContent process it killed even while the app is in the
 * background. A booted page grows past 600 MB and is likely to be killed
 * again; an unbooted one stays near 235 MB. Booting waits for the page to be
 * shown, or for a CallKit answer that the app has to join. Swift joins an
 * answer with `nativeMedia` itself, and the app opens it from the native
 * pending answer on the next foreground, as it does for an answer given
 * before this listener exists. Resolves at once, with nothing, when the page
 * started visible or this is not the iOS app.
 */
export async function waitWhileStartedHidden(
  environment: HiddenStartEnvironment | undefined = iosEnvironment()
): Promise<HiddenStart | undefined> {
  if (!environment || environment.document.visibilityState !== 'hidden')
    return undefined;
  const { document, window, watchCallAnswered, onHold, now } = environment;
  const startedAt = now();
  onHold?.();
  let woken = false;
  let unwatch: Unwatch | undefined;

  const wake = await new Promise<HiddenStartWake>((resolve) => {
    const finish = (reason: HiddenStartWake) => {
      if (woken) return;
      woken = true;
      document.removeEventListener('visibilitychange', onVisibilityChange);
      window.removeEventListener('focus', onFocus);
      if (unwatch) fireAndForget(unwatch(), SURFACE);
      resolve(reason);
    };
    const onVisibilityChange = () => {
      if (document.visibilityState === 'visible') finish('shown');
    };
    // A focused page is in front even if WebKit misses a visibilitychange.
    const onFocus = () => finish('shown');
    document.addEventListener('visibilitychange', onVisibilityChange);
    window.addEventListener('focus', onFocus);
    if (watchCallAnswered) {
      fireAndForget(
        watchCalls(watchCallAnswered, (answer) => {
          if (answer.nativeMedia !== true) finish('call-answered');
        }),
        SURFACE
      );
    }
  });
  return { wake, startedAt, wokeAt: now() };

  async function watchCalls(
    watch: NonNullable<HiddenStartEnvironment['watchCallAnswered']>,
    onAnswer: (answer: CallAnswer) => void
  ) {
    const unregister = await watch(onAnswer);
    if (woken) return unregister();
    unwatch = unregister;
  }
}

function iosEnvironment(): HiddenStartEnvironment | undefined {
  if (!isPlatform('ios')) return undefined;
  return {
    document,
    window,
    watchCallAnswered: isNativeIosCallKitEnabled()
      ? watchNativeCallAnswered
      : undefined,
    onHold: holdBootedAppDuties,
    now: () => performance.now(),
  };
}

/**
 * Native code expects these from a loaded page right away: links opened while
 * boot is held are kept for the app's `navigate` listener, which native stops
 * buffering for after the first page, and an updated bundle is acknowledged,
 * or native reloads it again when the app comes back.
 */
function holdBootedAppDuties() {
  holdNavigation();
  if (LOADED_BUNDLE_BUILD !== undefined) {
    fireAndForget(
      invoke('ack_bundle_update_reload', {
        loadedBundleBuild: LOADED_BUNDLE_BUILD,
      }),
      SURFACE
    );
  }
}

async function watchNativeCallAnswered(
  onAnswer: (answer: CallAnswer) => void
): Promise<Unwatch> {
  const listener = await addPluginListener<CallAnswer>(
    'call-kit',
    'call-answered',
    onAnswer
  );
  return () => listener.unregister();
}

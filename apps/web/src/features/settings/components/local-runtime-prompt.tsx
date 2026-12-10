import { LocalRuntimeSetupDialog } from '@app/features/local-runtime/views/local-runtime-setup-dialog';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { isDesktopPlatform } from '@core/util/platform';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import {
  type MacrodInspection,
  type MacrodStatus,
  macrodInspect,
  macrodStatus,
  macrodSupport,
  onMacrodStatus,
} from '@macro/tauri/macrod';
import LaptopIcon from '@phosphor/laptop.svg';
import XIcon from '@phosphor/x.svg';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  type Accessor,
  createSignal,
  type JSX,
  onCleanup,
  onMount,
  Show,
  Suspense,
} from 'solid-js';

const LocalRuntimeSetup = lazyNamed(
  () => import('@app/features/local-runtime/local-runtime-setup'),
  'LocalRuntimeSetup'
);

const dismissal = createUserScopedStorage(
  'macro:local-runtime-prompt:dismissed'
);
const dismissalEvent = 'macro:local-runtime-prompt:dismissed';

/** The desktop bridge calls the invitation makes. */
export type LocalRuntimeBridge = {
  support: typeof macrodSupport;
  inspect: () => Promise<Pick<MacrodInspection, 'paired'>>;
  status: () => Promise<Pick<MacrodStatus, 'phase'>>;
  onStatus: (
    callback: (status: Pick<MacrodStatus, 'phase'>) => void
  ) => Promise<UnlistenFn>;
};

const TAURI_BRIDGE: LocalRuntimeBridge = {
  support: macrodSupport,
  inspect: macrodInspect,
  status: macrodStatus,
  onStatus: onMacrodStatus,
};

/**
 * Invite each desktop installation to set up its own bundled local runtime,
 * and run that setup in place. Renders nothing off the desktop app.
 */
export function LocalRuntimePrompt() {
  if (!isDesktopPlatform()) return null;
  const userId = useUserId();
  return (
    <LocalRuntimeInvitation
      userId={userId}
      bridge={TAURI_BRIDGE}
      setup={(setupProps) => (
        <Suspense fallback={null}>
          <LocalRuntimeSetup {...setupProps} />
        </Suspense>
      )}
    />
  );
}

/**
 * {@link LocalRuntimePrompt} over a given bridge, with the setup it opens
 * supplied by the caller.
 */
export function LocalRuntimeInvitation(props: {
  userId: Accessor<string | undefined>;
  bridge: LocalRuntimeBridge;
  setup: (props: {
    defaultWorkspace?: string;
    autoStart: boolean;
    onClose: () => void;
  }) => JSX.Element;
}) {
  const userId = () => props.userId();
  const bridge = props.bridge;
  const [available, setAvailable] = createSignal(false);
  const [setupOpen, setSetupOpen] = createSignal(false);
  const [defaultWorkspace, setDefaultWorkspace] = createSignal<string>();
  const [dismissalVersion, setDismissalVersion] = createSignal(0);

  const refreshDismissal = () => {
    setDismissalVersion((version) => version + 1);
  };
  const onStorage = (event: StorageEvent) => {
    if (event.key?.startsWith('macro:local-runtime-prompt:dismissed:')) {
      refreshDismissal();
    }
  };
  const dismissed = () => {
    dismissalVersion();
    const id = userId();
    return Boolean(id && dismissal.read(id) === '1');
  };

  onMount(() => {
    let disposed = false;
    let runningObserved = false;
    let unlisten: UnlistenFn | undefined;
    let refreshVersion = 0;
    window.addEventListener(dismissalEvent, refreshDismissal);
    window.addEventListener('storage', onStorage);

    const refresh = async () => {
      const version = ++refreshVersion;
      try {
        const [config, status] = await Promise.all([
          bridge.inspect(),
          bridge.status(),
        ]);
        if (!disposed && !runningObserved && version === refreshVersion) {
          setAvailable(!config.paired && status.phase !== 'running');
        }
      } catch (error) {
        console.error('could not inspect the local agent runtime', error);
      }
    };

    const inspect = async () => {
      try {
        const support = await bridge.support();
        if (!support.supported || disposed) return;
        setDefaultWorkspace(support.defaultWorkspace ?? undefined);
        fireAndForget(refresh(), 'local-runtime-prompt.refresh');
        fireAndForget(
          (async () => {
            try {
              const stop = await bridge.onStatus((status) => {
                if (status.phase === 'running') {
                  runningObserved = true;
                  setAvailable(false);
                }
              });
              if (disposed) {
                fireAndForget(stop(), 'local-runtime-prompt.unlisten');
                return;
              }
              unlisten = stop;
              await refresh();
            } catch (error) {
              console.error('could not watch the local agent runtime', error);
            }
          })(),
          'local-runtime-prompt.watch'
        );
      } catch (error) {
        console.error('could not check local agent support', error);
      }
    };
    fireAndForget(inspect(), 'local-runtime-prompt.inspect');

    onCleanup(() => {
      disposed = true;
      const stop = unlisten;
      if (stop) fireAndForget(stop(), 'local-runtime-prompt.unlisten');
      window.removeEventListener(dismissalEvent, refreshDismissal);
      window.removeEventListener('storage', onStorage);
    });
  });

  const dismiss = () => {
    const id = userId();
    if (id) dismissal.write(id, '1');
    window.dispatchEvent(new Event(dismissalEvent));
  };

  return (
    <>
      <Show when={available() && !dismissed()}>
        <div class="mb-3 flex items-center gap-1 rounded-xl border border-edge-muted bg-surface p-1.5 text-ink">
          <button
            type="button"
            class="flex min-w-0 flex-1 items-center gap-3 rounded-lg px-2 py-1.5 text-left transition-colors hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            onClick={() => setSetupOpen(true)}
          >
            <LaptopIcon
              class="size-5 shrink-0 text-accent"
              aria-hidden="true"
            />
            <span class="min-w-0 flex-1">
              <span class="block text-sm font-medium">
                Run agents on this computer
              </span>
              <span class="block text-xs text-ink-muted">
                Use your installed agents and local files in Macro.
              </span>
            </span>
            <span class="shrink-0 text-xs font-medium text-accent">Set up</span>
          </button>
          <button
            type="button"
            class="flex size-8 shrink-0 items-center justify-center rounded-lg text-ink-muted hover:bg-hover hover:text-ink focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            aria-label="Dismiss Run agents on this computer"
            onClick={dismiss}
          >
            <XIcon class="size-4" aria-hidden="true" />
          </button>
        </div>
      </Show>
      {/* Outside the invitation, which hides once the runtime starts mid-setup. */}
      <LocalRuntimeSetupDialog
        open={setupOpen()}
        onClose={() => setSetupOpen(false)}
      >
        <Show when={setupOpen()}>
          {props.setup({
            defaultWorkspace: defaultWorkspace(),
            autoStart: true,
            onClose: () => setSetupOpen(false),
          })}
        </Show>
      </LocalRuntimeSetupDialog>
    </>
  );
}

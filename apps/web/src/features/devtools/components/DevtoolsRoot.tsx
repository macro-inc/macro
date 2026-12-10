import { createLocalClient, setDevtoolsActive } from '@app/lib/devtools';
import { startDevtoolsBridge } from '@app/lib/devtools/remote/bridge';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import {
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { useDevtoolsGate } from '../primitives/allowed';
import {
  createDevtoolsShell,
  DevtoolsShellContext,
  devtoolsWindow,
  setDevtoolsWindow,
} from '../primitives/shell';
import { QuickControls } from '../quick/QuickControls';
import { DEFINED_TABS, DevtoolsPanel } from './DevtoolsPanel';
import { DevtoolsSheet } from './DevtoolsSheet';
import { FloatingWindow } from './FloatingWindow';

/**
 * Each `install/<id>.ts` starts one source's reporting and returns its
 * cleanup. A test beside an installer is not one.
 */
const INSTALLERS = Object.values(
  import.meta.glob<{ default: () => () => void }>([
    '../install/*.ts',
    '!../install/*.test.ts',
  ])
);

/**
 * Devtools in the app: turns recording on for a user the gate allows, loads
 * the installers, lets devtools windows read this tab, and shows the window
 * when it is open. A touch device gets the sheet in its place.
 */
export default function DevtoolsRoot() {
  const gate = useDevtoolsGate();
  const local = createLocalClient();
  const shell = createDevtoolsShell(() => local);

  // The gate's last answer. While it loads, recording stays as it is:
  // turning it off would clear the latch that keeps devtools on across a
  // reload.
  const allowed = createMemo<boolean | undefined>((last) => {
    const state = gate();
    return state === 'loading' ? last : state === 'allowed';
  });
  // The panel lists the sources when it mounts, so it waits for the
  // installers to register theirs.
  const [installed, setInstalled] = createSignal(false);

  createEffect(
    on(allowed, (isAllowed) => {
      if (isAllowed === undefined) return;

      setDevtoolsActive(isAllowed);
      if (!isAllowed) return;

      const cleanups: (() => void)[] = [];
      let stopped = false;
      onCleanup(() => {
        stopped = true;
        setInstalled(false);
        // One cleanup that throws must not leave the others installed.
        for (const cleanup of cleanups) {
          try {
            cleanup();
          } catch (error) {
            Telemetry.error(error, { surface: 'devtools' });
          }
        }
      });

      const install = async (load: (typeof INSTALLERS)[number]) => {
        const installer = await load();
        // The gate can close while the installer's chunk loads.
        if (!stopped) cleanups.push(installer.default());
      };
      const installAll = async () => {
        const results = await Promise.allSettled(INSTALLERS.map(install));
        for (const result of results) {
          if (result.status === 'rejected')
            Telemetry.error(result.reason, { surface: 'devtools' });
        }
        if (stopped) return;

        // After the installers, not one of them: a devtools window asks for
        // the sources as soon as this tab says hello.
        try {
          cleanups.push(startDevtoolsBridge());
        } catch (error) {
          Telemetry.error(error, { surface: 'devtools' });
        }
        setInstalled(true);
      };
      fireAndForget(installAll(), 'devtools');
    })
  );

  return (
    <Show when={allowed() && installed()}>
      <DevtoolsShellContext.Provider value={shell}>
        <Show
          when={isTouchDevice()}
          fallback={
            <Show when={devtoolsWindow.open}>
              <FloatingWindow
                title="Devtools"
                state={devtoolsWindow}
                onChange={setDevtoolsWindow}
                onClose={() => setDevtoolsWindow('open', false)}
                quick={<QuickControls client={shell.live()} />}
              >
                <DevtoolsPanel />
              </FloatingWindow>
            </Show>
          }
        >
          {/* Stays mounted while closed, so the sheet can slide out. */}
          <DevtoolsSheet
            tabs={DEFINED_TABS}
            open={devtoolsWindow.open}
            onClose={() => setDevtoolsWindow('open', false)}
          />
        </Show>
      </DevtoolsShellContext.Provider>
    </Show>
  );
}

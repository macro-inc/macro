import '@fontsource-variable/inter';
import '../../../src/index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  DEFINED_TABS,
  DevtoolsPanel,
} from '../../../src/features/devtools/components/DevtoolsPanel';
import { DevtoolsSheet } from '../../../src/features/devtools/components/DevtoolsSheet';
import { FloatingWindow } from '../../../src/features/devtools/components/FloatingWindow';
import {
  createDevtoolsShell,
  DevtoolsShellContext,
  devtoolsWindow,
  setDevtoolsWindow,
} from '../../../src/features/devtools/primitives/shell';
import { QuickControls } from '../../../src/features/devtools/quick/QuickControls';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';
import type { DevtoolsEvent } from '../../../src/lib/devtools';
import { createFakeClient, type DevtoolsFixture } from './fake-client';
import { SHEET_SPEC_TABS } from './sheet/tabs';

/**
 * The devtools window and panel as the app mounts them, or the sheet on a
 * touch device, over a fake client built from every `<id>/fixture.ts`. No
 * gate, backend or sign-in.
 */
const FIXTURES = Object.values(
  import.meta.glob<{ default: DevtoolsFixture }>('./*/fixture.ts', {
    eager: true,
  })
).map((module) => module.default);

declare global {
  interface Window {
    devtoolsFixture: {
      /** Reports an event on the live client. */
      emit: (event: DevtoolsEvent) => void;
      /** Opens a `file` client with one source, as opening a capture does. */
      openCapture: (label: string) => void;
    };
  }
}

const live = createFakeClient(FIXTURES);
const shell = createDevtoolsShell(() => live);
const capture = createFakeClient(
  [
    {
      id: 'captured',
      title: 'Captured source',
      snapshot: { from: 'capture' },
      actions: { reset: () => null },
    },
  ],
  'file'
);

window.devtoolsFixture = {
  emit: live.emit,
  openCapture: (label) => shell.setClient(capture, label),
};

setDevtoolsWindow('open', true);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
for (const [name, value] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(name, value);

const root = document.getElementById('root');
if (root)
  render(
    () => (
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
                quick={<QuickControls client={live} />}
              >
                <DevtoolsPanel />
              </FloatingWindow>
            </Show>
          }
        >
          <DevtoolsSheet
            tabs={[...DEFINED_TABS, ...SHEET_SPEC_TABS]}
            open={devtoolsWindow.open}
            onClose={() => setDevtoolsWindow('open', false)}
          />
        </Show>
      </DevtoolsShellContext.Provider>
    ),
    root
  );

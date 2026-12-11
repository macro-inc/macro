import '@fontsource-variable/inter';
import '../../../src/index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import type { MacrodStatus } from '@macro/tauri/macrod';
import { Button } from '@ui';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import type {
  NewLocalAgent,
  SetupCapabilities,
} from '../../../src/features/local-runtime/core/setup';
import { LocalRuntimeSetupDialog } from '../../../src/features/local-runtime/views/local-runtime-setup-dialog';
import { LocalRuntimeSetupPanel } from '../../../src/features/local-runtime/views/local-runtime-setup-panel';
import { InstallSteps } from '../../../src/features/settings/components/runtime-setup-steps-install';
import {
  SettingsPage,
  SettingsSurface,
} from '../../../src/features/settings/primitives';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';

const params = new URLSearchParams(location.search);
document.documentElement.dataset.themeLight = String(
  params.get('theme') !== 'dark'
);
if (isTouchDevice() || params.get('touch') === 'true') {
  document.documentElement.dataset.touchDevice = 'true';
}
const theme = params.get('theme') === 'dark' ? macroDarkTheme : macroLightTheme;
for (const [token, value] of Object.entries(theme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}

/**
 * `dialog` renders the desktop bundled setup dialog (`scenario=happy|...`);
 * `install` renders the machine setup guide (`RuntimeSetupSteps`) inside the
 * real `SettingsPage` + `SettingsSurface` frame.
 */
const view = params.get('view') ?? 'dialog';

/**
 * `happy` connects and creates the agent; `fail-once` loses the first
 * pairing; `none` finds no agents; `hold` stops while linking;
 * `other-account` connects to a runtime paired to another account.
 */
const scenario = params.get('scenario') ?? 'happy';
const delay = Number(params.get('delay') ?? 150);

const RUNNING: MacrodStatus = {
  phase: 'running',
  agentId: 'claude-code',
  agentName: 'Claude Code',
  workspace: '/Users/sample/Macro',
  pairingCode: null,
  pairingExpiresAt: null,
  harnessId: 'harness-1',
  lastError: null,
};

const wait = (ms: number) =>
  new Promise<void>((resolve) => setTimeout(resolve, ms));

let connects = 0;
const capabilities: SetupCapabilities = {
  detectAgents: async () => {
    await wait(delay);
    return scenario === 'none'
      ? []
      : [
          {
            id: 'codex',
            name: 'Codex',
            note: null,
            needs_install: true,
          },
          {
            id: 'claude-code',
            name: 'Claude Code',
            note: null,
            needs_install: false,
          },
        ];
  },
  startDaemon: async () => ({ ...RUNNING, phase: 'starting' }),
  waitForRunning: async (onPhase) => {
    connects++;
    onPhase('starting');
    await wait(delay);
    onPhase('pairing');
    if (scenario === 'hold') await new Promise(() => {});
    await wait(delay);
    if (scenario === 'fail-once' && connects === 1) {
      throw new Error('The pairing code expired before it was approved.');
    }
    return RUNNING;
  },
  allowPermissionBypass: async () => {},
  canUseRuntime: async () => scenario !== 'other-account',
  listAgents: async () => [],
  loadModels: async () => ({
    status: 'available',
    currentModel: 'sonnet',
    models: [{ id: 'sonnet', name: 'Sonnet' }],
  }),
  createAgent: async (agent: NewLocalAgent) => {
    await wait(delay);
    return { botId: 'bot-1', name: agent.name, handle: agent.handle };
  },
  sleep: wait,
};

function Fixture() {
  const [open, setOpen] = createSignal(true);
  const [action, setAction] = createSignal('');
  return (
    <main class="min-h-screen bg-panel p-6">
      <Button type="button" variant="secondary" onClick={() => setOpen(true)}>
        Open setup
      </Button>
      <p role="status" aria-label="Preview action" class="mt-3 text-sm">
        {action()}
      </p>
      <LocalRuntimeSetupDialog open={open()} onClose={() => setOpen(false)}>
        <Show when={open()}>
          <LocalRuntimeSetupPanel
            capabilities={capabilities}
            onOpenSession={(agent) => setAction(`Opened @${agent.handle}`)}
            defaultWorkspace="/Users/sample/Macro"
            autoStart={params.get('auto') !== 'false'}
            createsAgent={params.get('connect') !== 'true'}
            onConnected={(harnessId) => setAction(`Connected ${harnessId}`)}
            onClose={() => setOpen(false)}
          />
        </Show>
      </LocalRuntimeSetupDialog>
    </main>
  );
}

function InstallStepsFixture() {
  const [codeInput, setCodeInput] = createSignal('');
  return (
    <div class="h-screen">
      <SettingsPage
        title="New machine"
        showTitleInSheet
        description="Connect an agent running on your own machine."
        actions={
          <Button type="button" variant="ghost" size="sm">
            <ArrowLeftIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
            Back
          </Button>
        }
      >
        <section aria-label="New machine">
          <SettingsSurface class="@container p-6">
            <InstallSteps>
              <div class="flex flex-col gap-1.5">
                <label
                  for="harness-pairing-code"
                  class="text-xs font-medium text-ink"
                >
                  Pairing code
                </label>
                <div class="flex min-w-0 items-center gap-2 rounded-lg border border-edge-muted bg-ink/[0.025] px-3 py-2">
                  <input
                    id="harness-pairing-code"
                    autocomplete="off"
                    spellcheck={false}
                    class="min-w-0 flex-1 bg-transparent font-mono text-sm uppercase tracking-widest text-ink outline-none"
                    placeholder="KX7M-4QHD"
                    value={codeInput()}
                    onInput={(event) =>
                      setCodeInput(event.currentTarget.value.toUpperCase())
                    }
                  />
                </div>
                <p class="text-xs text-ink-extra-muted">
                  Already configured? Press <kbd>p</kbd> in macrod to get a new
                  code.
                </p>
              </div>
            </InstallSteps>
            <div class="mt-6 flex justify-end gap-2 border-t border-edge-muted pt-4">
              <Button type="button" variant="ghost" size="sm">
                Cancel
              </Button>
              <Button
                type="button"
                variant="primary"
                size="sm"
                disabled={codeInput().trim().length === 0}
              >
                Look up
              </Button>
            </div>
          </SettingsSurface>
        </section>
      </SettingsPage>
    </div>
  );
}

const root = document.getElementById('root');
if (root) {
  render(
    () => (view === 'install' ? <InstallStepsFixture /> : <Fixture />),
    root
  );
}

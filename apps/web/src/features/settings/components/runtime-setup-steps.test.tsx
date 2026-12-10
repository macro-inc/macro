import type { BundledRuntime } from '@app/features/local-runtime/core/setup';
import { LocalRuntimeSetupPanel } from '@app/features/local-runtime/views/local-runtime-setup-panel';
import type { MacrodStatus } from '@macro/tauri/macrod';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { RuntimeSetupSteps } from './runtime-setup-steps';

const RUNNING: MacrodStatus = {
  phase: 'running',
  agentId: 'claude-code',
  agentName: 'Claude Code',
  workspace: '/home/me/Macro',
  pairingCode: null,
  pairingExpiresAt: null,
  harnessId: 'harness-1',
  lastError: null,
};

/** Machine setup steps over a scripted bundled runtime. */
function renderSteps(bundled: BundledRuntime) {
  const [otherMachine, setOtherMachine] = createSignal(false);
  return render(() => (
    <RuntimeSetupSteps
      bundled={bundled}
      otherMachine={otherMachine()}
      onOtherMachine={setOtherMachine}
      thisComputer={({ defaultWorkspace }) => (
        <LocalRuntimeSetupPanel
          capabilities={{
            detectAgents: async () => [
              {
                id: 'claude-code',
                name: 'Claude Code',
                note: null,
                needs_install: false,
              },
            ],
            startDaemon: async () => RUNNING,
            waitForRunning: async () => RUNNING,
            allowPermissionBypass: async () => {},
            canUseRuntime: async () => true,
            listAgents: async () => [],
            loadModels: async () => ({ status: 'available', models: [] }),
            createAgent: async (agent) => ({
              botId: 'bot-1',
              name: agent.name,
              handle: agent.handle,
            }),
            sleep: async () => {},
          }}
          onOpenSession={() => {}}
          defaultWorkspace={defaultWorkspace}
        />
      )}
    >
      <input aria-label="Pairing code" />
    </RuntimeSetupSteps>
  ));
}

describe('RuntimeSetupSteps', () => {
  it('sets up this computer with the bundled macrod instead of installing it', async () => {
    renderSteps({ kind: 'available', defaultWorkspace: '/home/me/Macro' });

    expect(
      await screen.findByRole('button', { name: 'Set up Claude Code' })
    ).toBeTruthy();
    expect(screen.queryByText('Install macrod')).toBeNull();
    expect(screen.queryByRole('textbox', { name: 'Pairing code' })).toBeNull();

    // Another machine still gets the install steps and the pairing code.
    fireEvent.click(
      screen.getByRole('button', { name: 'Connect a different machine' })
    );
    expect(screen.getByText('Install macrod')).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Pairing code' })).toBeTruthy();
    fireEvent.click(
      screen.getByRole('button', { name: 'Set up this computer instead' })
    );
    expect(screen.queryByText('Install macrod')).toBeNull();
  });

  it('shows the install steps on a desktop build without the bundled macrod, and on the web', () => {
    renderSteps({ kind: 'unavailable' });

    expect(screen.getByText('Install macrod')).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Pairing code' })).toBeTruthy();
    expect(
      screen.queryByRole('button', { name: 'Set up this computer instead' })
    ).toBeNull();
  });
});

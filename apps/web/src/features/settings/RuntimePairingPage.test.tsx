import type { SetupCapabilities } from '@app/features/local-runtime/core/setup';
import { LocalRuntimeSetupPanel } from '@app/features/local-runtime/views/local-runtime-setup-panel';
import { UserContextProvider } from '@core/context/user';
import type { MacrodStatus } from '@macro/tauri/macrod';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { describe, expect, it, vi } from 'vitest';
import { RuntimePairingPage } from './RuntimePairingPage';

const RUNNING: MacrodStatus = {
  phase: 'running',
  agentId: 'claude-code',
  agentName: 'Claude Code',
  workspace: '/home/me/Macro',
  pairingCode: null,
  pairingExpiresAt: null,
  harnessId: 'harness-new',
  lastError: null,
};

function capabilities(
  createAgent: SetupCapabilities['createAgent'],
  canUseRuntime = true
) {
  return {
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
    canUseRuntime: async () => canUseRuntime,
    listAgents: async () => [],
    loadModels: async () => ({
      status: 'available' as const,
      models: [{ id: 'sonnet', name: 'Sonnet' }],
    }),
    createAgent,
    sleep: async () => {},
  } satisfies SetupCapabilities;
}

function renderFromAgentEditor(
  createAgent: SetupCapabilities['createAgent'],
  onClose: (harnessId?: string) => void,
  canUseRuntime = true
) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(() => (
    <QueryClientProvider client={client}>
      <UserContextProvider>
        <RuntimePairingPage
          onClose={onClose}
          createsAgent={false}
          bundled={() => ({
            kind: 'available',
            defaultWorkspace: '/home/me/Macro',
          })}
          thisComputer={(setup) => (
            <LocalRuntimeSetupPanel
              capabilities={capabilities(createAgent, canUseRuntime)}
              onOpenSession={() => {}}
              defaultWorkspace={setup.defaultWorkspace}
              createsAgent={setup.createsAgent}
              onConnected={setup.onConnected}
            />
          )}
        />
      </UserContextProvider>
    </QueryClientProvider>
  ));
}

describe('RuntimePairingPage from the agent editor on desktop', () => {
  it('connects this computer without making an agent and hands back its runtime on Close', async () => {
    const createAgent = vi.fn<SetupCapabilities['createAgent']>();
    const onClose = vi.fn();
    renderFromAgentEditor(createAgent, onClose);

    fireEvent.click(
      await screen.findByRole('button', { name: 'Set up Claude Code' })
    );
    expect(await screen.findByText('This computer is connected')).toBeTruthy();
    expect(
      screen.queryByRole('button', { name: 'Start a session' })
    ).toBeNull();
    expect(createAgent).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(onClose).toHaveBeenCalledWith('harness-new');
  });

  it('hands back no runtime when this computer belongs to another account', async () => {
    const onClose = vi.fn();
    renderFromAgentEditor(vi.fn(), onClose, false);

    fireEvent.click(
      await screen.findByRole('button', { name: 'Set up Claude Code' })
    );
    expect(
      await screen.findByText(
        'This computer is connected to another Macro account. Sign in with that account to run agents here.'
      )
    ).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(onClose).toHaveBeenCalledWith(undefined);
  });
});

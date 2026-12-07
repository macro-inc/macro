import { useCursorApiKeyStatusQuery } from '@queries/auth/cursor-api-key';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  openSettings: vi.fn(),
  openAgentsPage: vi.fn(),
  requestConnectApp: vi.fn(),
  connectedApps: new Set<string>(),
  /** Connected apps whose connection lacks the API their import reads. */
  importConnectable: new Set<string>(),
  cursor: {
    isSuccess: true,
    isLoading: false,
    get isPending(): boolean {
      return this.isLoading;
    },
    data: { registered: false },
  },
  codex: {
    isLoading: false,
    get isPending(): boolean {
      return this.isLoading;
    },
    data: { connected: false, environmentId: null as string | null },
  },
}));
vi.mock('@app/features/agents-view/primitives/open-page', () => ({
  openAgentsPage: mocks.openAgentsPage,
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({}),
}));
vi.mock('@queries/auth/codex', () => ({
  useCodexStatusQuery: vi.fn(() => mocks.codex),
}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: mocks.openSettings }),
}));
vi.mock('@core/connectors/pendingConnect', () => ({
  requestConnectApp: mocks.requestConnectApp,
}));
vi.mock('@core/connectors/ConnectorIcon', () => ({
  ConnectorIcon: () => <span data-connector-icon />,
}));
vi.mock('@queries/connectors', () => ({
  useConnectors: () => ({
    ready: () => true,
    connectedApps: () => mocks.connectedApps,
    app: (slug: string) =>
      mocks.connectedApps.has(slug)
        ? { importConnectable: mocks.importConnectable.has(slug) }
        : undefined,
  }),
}));
vi.mock('@queries/auth/cursor-api-key', () => ({
  useCursorApiKeyStatusQuery: vi.fn(() => mocks.cursor),
}));
// Reached through LexicalWrapperContext; the plugin barrel is far heavier
// than the context object this chip reads its selection from.
vi.mock('../../plugins', () => ({}));

import { AppConnectionContext } from '@core/connectors/connection-context';
import { ConnectApp } from './ConnectApp';

beforeEach(() => {
  vi.clearAllMocks();
  mocks.connectedApps.clear();
  mocks.importConnectable.clear();
  mocks.cursor.isLoading = false;
  mocks.codex.isLoading = false;
  mocks.codex.data = { connected: false, environmentId: null };
  mocks.cursor.data = { registered: false };
});

describe('connect-app chip', () => {
  it('connects in place when an agent session owns the continuation', () => {
    const connect = vi.fn(async () => {});
    render(() => (
      <AppConnectionContext.Provider value={{ connect, disabled: () => false }}>
        <ConnectApp
          appSlug="linear"
          name="Linear"
          target="connections"
          key="node"
          theme={{}}
        />
      </AppConnectionContext.Provider>
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Connect Linear' }));
    expect(connect).toHaveBeenCalledExactlyOnceWith({
      appSlug: 'linear',
      name: 'Linear',
    });
    expect(mocks.openAgentsPage).not.toHaveBeenCalled();
    expect(mocks.requestConnectApp).not.toHaveBeenCalled();
  });

  it('disables connection while the agent session cannot safely continue', () => {
    const connect = vi.fn(async () => {});
    render(() => (
      <AppConnectionContext.Provider value={{ connect, disabled: () => true }}>
        <ConnectApp
          appSlug="linear"
          name="Linear"
          target="connections"
          key="node"
          theme={{}}
        />
      </AppConnectionContext.Provider>
    ));
    const chip = screen.getByRole('button', { name: 'Connect Linear' });
    expect(chip.hasAttribute('disabled')).toBe(true);
    // A dead chip that looks live reads as a broken button.
    expect(chip.className).toContain('disabled:opacity-50');
    expect(connect).not.toHaveBeenCalled();
  });

  it("connects an importer's chip for the import", () => {
    const connect = vi.fn(async () => {});
    render(() => (
      <AppConnectionContext.Provider value={{ connect, disabled: () => false }}>
        <ConnectApp
          appSlug="notion"
          name="Notion"
          target="connections"
          surface="import"
          key="node"
          theme={{}}
        />
      </AppConnectionContext.Provider>
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Connect Notion' }));
    expect(connect).toHaveBeenCalledExactlyOnceWith({
      appSlug: 'notion',
      name: 'Notion',
      surface: 'import',
    });
  });

  it("keeps an importer's chip until the connection has what the import reads", () => {
    mocks.connectedApps.add('notion');
    mocks.importConnectable.add('notion');
    const chip = (surface?: 'import') =>
      render(() => (
        <ConnectApp
          appSlug="notion"
          name="Notion"
          target="connections"
          surface={surface}
          key="node"
          theme={{}}
        />
      ));
    const forImport = chip('import');
    forImport.getByRole('button', { name: 'Connect Notion' });
    fireEvent.click(forImport.getByRole('button', { name: 'Connect Notion' }));
    expect(mocks.requestConnectApp).toHaveBeenCalledWith(
      'notion',
      undefined,
      'import'
    );
    forImport.unmount();
    // A plain chip reads the tools connection as connected.
    const plain = chip();
    expect(plain.queryByRole('button', { name: 'Connect Notion' })).toBeNull();
  });

  it('sends an app chip to Integrations with the app queued', () => {
    render(() => (
      <ConnectApp
        appSlug="linear"
        name="Linear"
        target="connections"
        key="node"
        theme={{}}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Connect Linear' }));
    expect(mocks.requestConnectApp).toHaveBeenCalledWith(
      'linear',
      undefined,
      undefined
    );
    expect(mocks.openAgentsPage).toHaveBeenCalledWith({}, 'connections');
    expect(mocks.openSettings).not.toHaveBeenCalled();
  });

  it('sends a harness chip to the Harness page without touching app connections', () => {
    render(() => (
      <ConnectApp
        appSlug="cursor"
        name="Cursor"
        target="harness"
        key="node"
        theme={{}}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Connect Cursor' }));
    expect(mocks.openSettings).toHaveBeenCalledWith('Harness');
    expect(mocks.requestConnectApp).not.toHaveBeenCalled();
  });

  it('reads as connected once the reader has a Cursor key, and stops navigating', () => {
    mocks.cursor.data = { registered: true };
    render(() => (
      <ConnectApp
        appSlug="cursor"
        name="Cursor"
        target="harness"
        key="node"
        theme={{}}
      />
    ));
    const chip = screen.getByRole('button', { name: 'Cursor connected' });
    fireEvent.click(chip);
    expect(mocks.openSettings).not.toHaveBeenCalled();
  });

  it('keeps unknown harnesses connectable without fetching Cursor status', () => {
    mocks.cursor.data = { registered: true };
    render(() => (
      <ConnectApp
        appSlug="another-harness"
        name="Another harness"
        target="harness"
        key="node"
        theme={{}}
      />
    ));

    const enabled = vi.mocked(useCursorApiKeyStatusQuery).mock.calls[0][0];
    expect(enabled?.()).toBe(false);
    fireEvent.click(
      screen.getByRole('button', { name: 'Connect Another harness' })
    );
    expect(mocks.openSettings).toHaveBeenCalledWith('Harness');
  });

  it('holds the chip with a skeleton, not a connect action, while the harness status is loading', () => {
    mocks.cursor.isLoading = true;
    mocks.cursor.data = { registered: true };
    render(() => (
      <ConnectApp
        appSlug="cursor"
        name="Cursor"
        target="harness"
        key="node"
        theme={{}}
      />
    ));

    expect(screen.getByRole('status')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Connect Cursor' })).toBeNull();
  });

  it.each([['codex-cloud', 'Codex']])(
    'opens Harness settings for an unconnected %s account',
    (appSlug, name) => {
      render(() => (
        <ConnectApp
          appSlug={appSlug}
          name={name}
          target="harness"
          key="node"
          theme={{}}
        />
      ));
      fireEvent.click(screen.getByRole('button', { name: `Connect ${name}` }));
      expect(mocks.openSettings).toHaveBeenCalledWith('Harness');
      expect(mocks.requestConnectApp).not.toHaveBeenCalled();
    }
  );

  it.each([['codex-cloud', 'Codex']])(
    'recognizes the reader’s connected %s account',
    (appSlug, name) => {
      mocks.codex.data = { connected: true, environmentId: 'env-selected' };
      render(() => (
        <ConnectApp
          appSlug={appSlug}
          name={name}
          target="harness"
          key="node"
          theme={{}}
        />
      ));
      fireEvent.click(
        screen.getByRole('button', { name: `${name} connected` })
      );
      expect(mocks.openSettings).not.toHaveBeenCalled();
    }
  );

  it('keeps Codex setup available until an environment is selected', () => {
    mocks.codex.data = { connected: true, environmentId: null };
    render(() => (
      <ConnectApp
        appSlug="codex-cloud"
        name="Codex"
        target="harness"
        key="node"
        theme={{}}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Connect Codex' }));
    expect(mocks.openSettings).toHaveBeenCalledWith('Harness');
  });

  it('does not let a Cursor key satisfy an app chip for an app of the same name', () => {
    mocks.cursor.data = { registered: true };
    render(() => (
      <ConnectApp
        appSlug="cursor"
        name="Cursor"
        target="connections"
        key="node"
        theme={{}}
      />
    ));
    expect(screen.getByRole('button', { name: 'Connect Cursor' })).toBeTruthy();
  });
});

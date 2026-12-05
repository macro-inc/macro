import { cleanup, render } from '@solidjs/testing-library';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  type ChannelsViewContext,
  ChannelsViewProvider,
  useChannelsView,
} from './channels-view-context';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(async (..._args: unknown[]) => {}),
  params: {} as { channelId?: string },
  /** The preview guard: claims a selection after the route changes. */
  selectPreview: vi.fn((..._args: unknown[]) => true),
  /** The preview guard's check before navigating. */
  canSelectPreview: vi.fn((..._args: unknown[]) => true),
}));

vi.mock('@app/components/view-shell', () => ({
  useViewShell: () => ({ breakpoints: {} }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false }),
}));
vi.mock('@app/lib/persistence', () => ({
  makePersistedState: <T,>(store: T) => store,
}));
vi.mock('./persistence', () => ({
  createChannelsViewPersistence: () => ({}),
}));
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/split-router')>()),
  useNavigate: () => mocks.navigate,
  useRouteParams: () => mocks.params,
  createSearchParams: () => [{ tab: 'browse' }, vi.fn()],
}));
vi.mock('@app/routes/routes', () => ({
  channelDetailRoute: { id: 'channel-detail' },
  channelsSplitRoute: { id: 'channels' },
}));
vi.mock('@components/app/createPreviewSelectionGuard', () => ({
  createPreviewSelectionGuard: () =>
    Object.assign(mocks.selectPreview, {
      canSelect: mocks.canSelectPreview,
    }),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ handle: { id: 'channels-panel' } }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

function mount() {
  const [params, setParams] = createStore<{ channelId?: string }>({});
  mocks.params = params;
  let view!: ChannelsViewContext;
  function ReadContext() {
    view = useChannelsView();
    return null;
  }
  render(() => (
    <ChannelsViewProvider>
      <ReadContext />
    </ChannelsViewProvider>
  ));
  return { view, setParams };
}

describe('a conversation another split already shows', () => {
  it('keeps the rail split active for a preview that follows the keyboard', () => {
    const { view } = mount();
    view.setSelectedChannel(
      { type: 'channel', id: 'channel-b' },
      { keepActive: true }
    );
    expect(mocks.canSelectPreview).toHaveBeenLastCalledWith(
      { type: 'channel', id: 'channel-b' },
      undefined,
      { keepActive: true }
    );
  });

  it('still brings the other split forward for a click or Enter', () => {
    const { view } = mount();
    view.setSelectedChannel(
      { type: 'channel', id: 'channel-b' },
      { focusComposer: true }
    );
    const [selection, , options] = mocks.canSelectPreview.mock.lastCall ?? [];
    expect(selection).toEqual({ type: 'channel', id: 'channel-b' });
    expect(options).not.toMatchObject({ keepActive: true });
  });

  it('keeps the rail split active when Back reaches it', () => {
    const { setParams } = mount();
    setParams({ channelId: 'channel-a' });
    expect(mocks.selectPreview).toHaveBeenLastCalledWith(
      expect.objectContaining({ type: 'channel', id: 'channel-a' }),
      undefined,
      { keepActive: true }
    );
  });
});

import { Telemetry } from '@macro-inc/observability';
import { render } from '@solidjs/testing-library';
import { err, ok } from 'neverthrow';
import type { ParentProps } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ScreenTransport } from './transports/types';
import type { AgentScreenModel } from './views/shared/agent-screen-model';

type ListedHarness = { id: string; access: string; name: string };
type HarnessesQuery = {
  isPending: boolean;
  isFetching: boolean;
  data: ListedHarness[] | undefined;
  dataUpdatedAt: number;
  errorUpdatedAt: number;
  error: unknown;
  refetch: () => Promise<unknown>;
};

const route = vi.hoisted(() => ({
  harnesses: undefined as unknown,
  model: undefined as AgentScreenModel | undefined,
  viewSpan: undefined as unknown,
  closePane: (() => {}) as () => void,
}));

vi.mock('@components/app/split-layout/split-router/app-route-shell', () => ({
  withAuth: <Props,>(View: (props: Props) => unknown) => View,
}));
vi.mock('@app/observability/flow', () => ({
  TraceFlow: (props: ParentProps) => <>{props.children}</>,
  useFlow: () => ({
    get span() {
      return route.viewSpan;
    },
  }),
  usePending: () => {},
}));
vi.mock('@app/lib/split-router', () => ({ useRouteParams: () => ({}) }));
vi.mock('@app/routes/routes', () => ({ agentScreenRoute: {} }));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanel: () => ({ handle: { close: () => route.closePane() } }),
  useSplitDisplayName: () => {},
}));
vi.mock('@queries/harnesses/harnesses', () => ({
  useHarnessesQuery: () => route.harnesses,
  invalidateHarnesses: async () => {},
}));
vi.mock('@queries/computers/computers', () => ({
  useComputersQuery: () => ({ isPending: true, data: undefined }),
  useSetComputerPowerMutation: () => ({}),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => undefined }));
vi.mock('@core/user', () => ({
  getDisplayName: () => '',
  getDisplayNameParts: () => undefined,
  tryMacroId: (id: string) => id,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: () => {} },
}));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('./queries/screen-tickets', () => ({ requestScreenTicket: vi.fn() }));
vi.mock('./transports/vnc', () => {
  const transport: ScreenTransport = {
    kind: 'vnc',
    connect: async () => ({
      sendInput: () => {},
      takeOver: () => {},
      handBack: () => {},
      stop: () => {},
      close: () => {},
    }),
  };
  return { VNC_TRANSPORT: transport };
});
// The view itself is tested apart; here it only mounts the picture element.
vi.mock('./views/agent-screen', () => ({
  AgentScreen: (props: { model: AgentScreenModel }) => {
    route.model = props.model;
    props.model.session.attach(document.createElement('div'));
    return null;
  },
}));
vi.mock('./views/mobile/agent-screen', () => ({
  MobileAgentScreen: () => null,
}));

import { requestScreenTicket } from './queries/screen-tickets';
import { AgentScreenView } from './route-views';

const TICKET = { socketUrl: 'wss://screen.test/ws?ticket=t1', expiresAt: '' };
const OTHER: ListedHarness = { id: 'harness-2', access: 'owner', name: 'Ada' };
const WATCHED: ListedHarness = {
  id: 'harness-1',
  access: 'owner',
  name: 'Scout',
};

let setHarnesses: (next: Partial<HarnessesQuery>) => void;
let refetch: ReturnType<typeof vi.fn<() => Promise<undefined>>>;
let setAttr: ReturnType<typeof vi.spyOn>;

function harnessList(initial: Partial<HarnessesQuery>) {
  refetch = vi.fn(async () => undefined);
  const [query, set] = createStore<HarnessesQuery>({
    isPending: false,
    isFetching: false,
    data: undefined,
    dataUpdatedAt: 0,
    errorUpdatedAt: 0,
    error: null,
    refetch: () => refetch(),
    ...initial,
  });
  route.harnesses = query;
  setHarnesses = (next) => set(next);
}

function status() {
  return route.model?.session.store.status;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(requestScreenTicket).mockReset();
  const viewSpan = Telemetry.span('view.agent_screen');
  setAttr = vi.spyOn(viewSpan, 'setAttr');
  route.viewSpan = viewSpan;
  route.model = undefined;
});
afterEach(() => vi.useRealTimers());

describe('AgentScreenView', () => {
  it('mints a ticket for a computer the list never had, and shows deleted when it comes back not found', async () => {
    harnessList({ data: [OTHER], dataUpdatedAt: Date.now() + 1 });
    vi.mocked(requestScreenTicket).mockResolvedValue(err('notFound'));
    const { unmount } = render(() => <AgentScreenView harnessId="harness-1" />);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(requestScreenTicket).toHaveBeenCalledOnce();
    expect(status()).toEqual({ kind: 'ended', reason: 'deleted' });
    expect(setAttr).toHaveBeenCalledWith('computer.screen.outcome', 'deleted');
    unmount();
  });

  it('keeps the access message for a computer the list never had when its ticket is refused', async () => {
    harnessList({ data: [OTHER], dataUpdatedAt: Date.now() + 1 });
    vi.mocked(requestScreenTicket).mockResolvedValue(err('forbidden'));
    const { unmount } = render(() => <AgentScreenView harnessId="harness-1" />);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(requestScreenTicket).toHaveBeenCalledOnce();
    expect(status()).toEqual({ kind: 'denied', reason: 'cannotWatch' });
    unmount();
  });

  it('shows deleted, without another ticket, when the list drops a computer it had while the view is open', async () => {
    harnessList({ data: [WATCHED, OTHER], dataUpdatedAt: Date.now() + 1 });
    vi.mocked(requestScreenTicket).mockResolvedValue(ok(TICKET));
    const { unmount } = render(() => <AgentScreenView harnessId="harness-1" />);
    await vi.advanceTimersByTimeAsync(0);
    expect(status()).toEqual({ kind: 'live' });

    setHarnesses({ data: [OTHER], dataUpdatedAt: Date.now() + 2 });
    await vi.advanceTimersByTimeAsync(60_000);

    expect(status()).toEqual({ kind: 'ended', reason: 'deleted' });
    expect(requestScreenTicket).toHaveBeenCalledOnce();
    expect(setAttr).toHaveBeenCalledWith('computer.screen.outcome', 'deleted');
    unmount();
  });

  it('asks again at open when a list from before lacks the computer, even with a poll in flight, and waits for the answer', async () => {
    harnessList({
      data: [OTHER],
      dataUpdatedAt: Date.now() - 1_000,
      isFetching: true,
    });
    vi.mocked(requestScreenTicket).mockResolvedValue(ok(TICKET));
    const { unmount } = render(() => <AgentScreenView harnessId="harness-1" />);
    await vi.advanceTimersByTimeAsync(0);

    expect(refetch).toHaveBeenCalledOnce();
    expect(requestScreenTicket).not.toHaveBeenCalled();
    expect(status()).toEqual({ kind: 'connecting' });

    // The computer is new: the fresh list has it.
    setHarnesses({
      data: [WATCHED, OTHER],
      dataUpdatedAt: Date.now() + 1,
      isFetching: false,
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(requestScreenTicket).toHaveBeenCalledOnce();
    expect(status()).toEqual({ kind: 'live' });
    unmount();
  });

  it('closes its pane from Close', async () => {
    harnessList({ data: [WATCHED], dataUpdatedAt: Date.now() + 1 });
    vi.mocked(requestScreenTicket).mockResolvedValue(ok(TICKET));
    const closePane = vi.fn();
    route.closePane = closePane;
    const { unmount } = render(() => <AgentScreenView harnessId="harness-1" />);
    await vi.advanceTimersByTimeAsync(0);

    route.model?.close?.();
    expect(closePane).toHaveBeenCalledOnce();
    unmount();
  });
});

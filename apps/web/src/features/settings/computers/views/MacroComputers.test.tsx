/**
 * @vitest-environment jsdom
 */

import { ThrownResultError } from '@core/util/result';
import type { ComputerStatus, SizeOffer } from '@service-auth/computers';
import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { createSignal, For } from 'solid-js';
import { beforeAll, beforeEach, expect, it, vi } from 'vitest';
import {
  computerSetupRequest,
  requestComputerSetup,
} from '../primitives/setup-request';
import { GetComputerEntry } from './get-computer-entry';
import { MacroComputers } from './MacroComputers';

/** Machines as Harness lays it out: Get a computer on top, the list below. */
function Machines() {
  const [buying, setBuying] = createSignal(false);
  return (
    <>
      <GetComputerEntry onGet={() => setBuying(true)} />
      <MacroComputers
        harnesses={[]}
        buying={buying()}
        onBuyingChange={setBuying}
      />
    </>
  );
}

const mocks = vi.hoisted(() => ({
  rollout: true,
  offers: [] as SizeOffer[],
  offersError: undefined as unknown,
  offersPending: false,
  refetchOffers: vi.fn(),
  openSettings: vi.fn(),
  computers: [] as ComputerStatus[],
  release: vi.fn(),
  retry: vi.fn(),
  confirm: vi.fn(),
  toastFailure: vi.fn(),
  purchase: vi.fn(),
  toastSuccess: vi.fn(),
  fetchComputers: vi.fn(),
}));

vi.mock('@queries/computers/computers', () => ({
  useMacroComputersRollout: () => () => ({
    enabled: mocks.rollout,
    loading: false,
  }),
  useComputerOffersQuery: () => ({
    get isPending() {
      return mocks.offersPending;
    },
    get isFetching() {
      return mocks.offersPending;
    },
    refetch: mocks.refetchOffers,
    get isError() {
      return !mocks.offersPending && mocks.offersError !== undefined;
    },
    get isSuccess() {
      return !mocks.offersPending && mocks.offersError === undefined;
    },
    get error() {
      return mocks.offersError;
    },
    get data() {
      return mocks.offersPending || mocks.offersError !== undefined
        ? undefined
        : mocks.offers;
    },
  }),
  fetchComputers: mocks.fetchComputers,
  usePurchaseComputerMutation: () => ({
    mutateAsync: mocks.purchase,
    isPending: false,
  }),
  useSetComputerPowerMutation: () => ({ isPending: false }),
  useComputerUsageQuery: () => ({ isPending: true }),
  useReleaseComputerMutation: () => ({
    isPending: false,
    mutateAsync: mocks.release,
  }),
  useRetryComputerMutation: () => ({
    isPending: false,
    mutateAsync: mocks.retry,
  }),
}));

vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: mocks.openSettings }),
}));

vi.mock('@queries/agents/agents', () => ({
  useAgentsQuery: () => ({ isSuccess: true, data: [] }),
}));

vi.mock('@queries/computers/claude', () => ({
  useClaudeModeQuery: () => ({ isSuccess: false }),
  useClaudeSignOutMutation: () => ({ isPending: false }),
}));

vi.mock('./computer-setup-dialog', () => ({
  ComputerSetupSteps: (props: { step: string; computer: { id: string } }) => (
    <p data-testid="setup-step">{`${props.computer.id}:${props.step}`}</p>
  ),
  StepHeader: () => null,
  computerConnected: () => false,
  defaultAgentName: () => "Maya's Agent",
}));

vi.mock('@queries/harnesses/harnesses', () => ({
  useHarnessesQuery: () => ({ isSuccess: true, data: [] }),
}));

vi.mock('./claude-sign-in-dialog', () => ({
  ClaudeSignInDialog: () => null,
}));

// The menu's own rendering is the design system's; these tests cover which
// items a computer offers.
vi.mock('../components/computer-actions-menu', () => ({
  ComputerActionsMenu: (props: {
    items: { label: string; onSelect: () => void }[];
  }) => (
    <For each={props.items}>
      {(item) => (
        <button type="button" role="menuitem" onClick={item.onSelect}>
          {item.label}
        </button>
      )}
    </For>
  ),
}));

vi.mock('../primitives/team-computers', () => ({
  useTeamComputers: () => ({
    enabled: () => true,
    canPurchase: () => mocks.rollout,
    computers: () => mocks.computers,
    failed: () => false,
  }),
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: mocks.rollout, loading: false }),
}));

vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));

vi.mock('@core/user', () => ({
  getDisplayNameParts: () => ({
    firstName: 'Maya',
    lastName: '',
    fullName: '',
  }),
  tryMacroId: (id: string) => id,
}));

vi.mock('@queries/team/teams', () => ({
  useIsTeamAdmin: () => () => true,
  useIsTeamOwner: () => () => true,
}));

vi.mock('@ui', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@ui')>()),
  confirmDialog: mocks.confirm,
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.toastSuccess, failure: mocks.toastFailure },
}));

beforeAll(() => {
  vi.stubGlobal('scrollTo', vi.fn());
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.rollout = true;
  mocks.offersError = undefined;
  mocks.offersPending = false;
  mocks.computers = [];
  mocks.offers = [
    {
      size: 'standard',
      vcpus: 2,
      memoryGb: 8,
      diskGb: 64,
      soldOut: false,
    },
    {
      size: 'large',
      vcpus: 4,
      memoryGb: 16,
      diskGb: 128,
      soldOut: false,
    },
    {
      size: 'xl',
      vcpus: 8,
      memoryGb: 32,
      diskGb: 256,
      soldOut: true,
    },
  ];
});

it('gets the chosen size, and keeps sold-out sizes out of reach', async () => {
  mocks.purchase
    .mockRejectedValueOnce(
      new ThrownResultError([
        {
          code: 'PURCHASE_CONFLICT',
          message: 'That size just sold out.',
        },
      ])
    )
    .mockResolvedValueOnce({ computerId: 'computer-1', state: 'confirming' });

  render(() => <Machines />);

  fireEvent.click(screen.getByRole('button', { name: 'Get a computer' }));
  await screen.findByRole('dialog');
  expect(screen.getByRole('radio', { name: 'XL' })).toHaveProperty(
    'disabled',
    true
  );

  expect(screen.getByText('Sold out')).toBeTruthy();

  fireEvent.click(screen.getByRole('radio', { name: 'Large' }));
  const buyButton = screen.getByRole('button', { name: 'Buy' });

  fireEvent.click(buyButton);
  // The translated message, not the server's wording.
  expect((await screen.findByRole('alert')).textContent).toBe(
    'That size just sold out, or an earlier attempt is still being confirmed.'
  );
  expect(mocks.purchase).toHaveBeenNthCalledWith(1, {
    purchaseKey: expect.any(String),
    size: 'large',
    name: "Maya's Agent Box",
    parentSpan: expect.anything(),
  });

  fireEvent.input(screen.getByLabelText('Name'), {
    target: { value: '  Build machine  ' },
  });
  mocks.fetchComputers.mockResolvedValue([
    { id: 'computer-1', status: 'ready' },
  ]);
  fireEvent.click(buyButton);
  expect(
    screen.getByRole('button', { name: 'Getting your computer…' })
  ).toBeTruthy();
  // One status, on the button: no second line under it.
  expect(screen.queryByText('Starting it…')).toBeNull();
  // Once it is bought, the same dialog finishes setup, with no steps.
  // The team's list doesn't have it yet: the dialog waits on it, unstepped.
  await screen.findByRole('heading', { name: "Setting up Maya's Agent" });
  expect(screen.queryByRole('list', { name: 'Setup steps' })).toBeNull();
  expect(mocks.toastSuccess).not.toHaveBeenCalled();
  // The retry reuses the dialog's key, so it can never get a second computer.
  expect(mocks.purchase).toHaveBeenNthCalledWith(2, {
    purchaseKey: mocks.purchase.mock.calls[0][0].purchaseKey,
    size: 'large',
    name: 'Build machine',
    parentSpan: expect.anything(),
  });
});

it('marks a size with no room and buys the next one on sale', async () => {
  mocks.purchase.mockRejectedValueOnce(
    new ThrownResultError([{ code: 'NO_ROOM', message: 'no_room' }])
  );
  render(() => <Machines />);
  fireEvent.click(screen.getByRole('button', { name: 'Get a computer' }));
  await screen.findByRole('dialog');
  fireEvent.click(screen.getByRole('button', { name: 'Buy' }));

  expect((await screen.findByRole('alert')).textContent).toContain(
    'No room for a Standard computer'
  );
  expect(screen.getByRole('radio', { name: 'Standard' })).toHaveProperty(
    'disabled',
    true
  );
  expect(screen.getByRole('radio', { name: 'Large' })).toHaveProperty(
    'checked',
    true
  );
});

it('says why a computer failed and offers Retry setup on its row, and only there', async () => {
  const failed: ComputerStatus = {
    id: 'computer-1',
    name: 'Build machine',
    size: 'standard',
    vcpus: 4,
    memoryGib: 8,
    diskGib: 100,
    catalogEntry: 'standard@2026-11',
    status: 'failed',
    poweredOn: true,
    agentCount: 0,
    purchasedBy: 'viewer',
    createdAt: '2026-01-01T00:00:00Z',
  };
  // The fail-fast state's reason, as the API sends it.
  Reflect.set(failed, 'failureReason', 'The host ran out of disk.');
  mocks.computers = [failed, { ...failed, id: 'computer-2', status: 'ready' }];
  mocks.retry.mockResolvedValueOnce({ ...failed, status: 'setting_up' });

  render(() => <Machines />);

  expect(
    screen.getByText(/Setup failed: The host ran out of disk\./)
  ).toBeTruthy();
  // Only the ready computer, whose guided setup is not done, offers it.
  expect(screen.getAllByRole('button', { name: 'Finish setup' })).toHaveLength(
    1
  );
  // The row's action, not a second Retry in its menu.
  expect(screen.queryByRole('menuitem', { name: 'Retry' })).toBeNull();
  const retry = screen.getAllByRole('button', { name: 'Retry setup' });
  expect(retry).toHaveLength(1);
  fireEvent.click(retry[0]);
  await waitFor(() => expect(mocks.retry).toHaveBeenCalledWith('computer-1'));
  expect(mocks.toastFailure).not.toHaveBeenCalled();
});

it('offers no power or release while a purchase is being converted', () => {
  mocks.computers = [
    {
      id: 'computer-1',
      name: 'Build machine',
      size: 'standard',
      vcpus: 4,
      memoryGib: 8,
      diskGib: 100,
      catalogEntry: 'standard@2026-11',
      status: 'purchasing',
      setup: { step: 'creating', position: 1, total: 4 },
      poweredOn: false,
      agentCount: 0,
      purchasedBy: 'viewer',
      createdAt: '2026-01-01T00:00:00Z',
    },
  ];

  render(() => <Machines />);

  expect(screen.queryAllByRole('menuitem')).toEqual([]);
});

it('keeps existing computers and release available with rollout off while hiding purchase', async () => {
  mocks.rollout = false;
  mocks.computers = [
    {
      id: 'computer-1',
      name: 'Build machine',
      size: 'standard',
      vcpus: 4,
      memoryGib: 8,
      diskGib: 100,
      catalogEntry: 'standard@2026-11',
      status: 'ready',
      poweredOn: true,
      agentCount: 0,
      purchasedBy: 'viewer',
      createdAt: '2026-01-01T00:00:00Z',
    },
  ];
  render(() => <Machines />);
  expect(screen.getByText('Build machine')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Get a computer' })).toBeNull();
  fireEvent.click(screen.getByRole('menuitem', { name: 'Release now' }));
  expect(await screen.findByLabelText(/Type/)).toBeTruthy();
});

it('offers Finish setup until setup is done, and nothing once Claude is signed in', () => {
  const harness = {
    id: 'harness-build',
    name: 'Build machine',
    kind: 'macrod' as const,
    owner: { type: 'user' as const, user_id: 'viewer' },
    access: 'owner' as const,
    shared_team_ids: [],
    created_by: 'viewer',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    connected: true,
    last_connected_at: null,
    allow_permission_bypass: true,
    computer_id: 'computer-1',
    claude_mode: 'own_account' as const,
  };
  const computer: ComputerStatus = {
    id: 'computer-1',
    name: 'Build machine',
    size: 'standard',
    vcpus: 4,
    memoryGib: 8,
    diskGib: 100,
    catalogEntry: 'standard@2026-11',
    status: 'ready',
    poweredOn: true,
    agentCount: 0,
    purchasedBy: 'viewer',
    createdAt: '2026-01-01T00:00:00Z',
    harnessId: 'harness-build',
    setupCompletedAt: null,
  };
  mocks.computers = [computer];
  const first = render(() => (
    <MacroComputers
      harnesses={[harness]}
      buying={false}
      onBuyingChange={() => {}}
    />
  ));
  expect(screen.getByRole('button', { name: 'Finish setup' })).toBeTruthy();
  expect(
    screen.queryByRole('button', { name: 'Sign in with Claude' })
  ).toBeNull();
  first.unmount();

  mocks.computers = [{ ...computer, setupCompletedAt: '2026-01-02T00:00:00Z' }];
  const second = render(() => (
    <MacroComputers
      harnesses={[harness]}
      buying={false}
      onBuyingChange={() => {}}
    />
  ));
  // Signed in with Claude and not expired: nothing to do.
  expect(
    screen.queryByRole('button', { name: 'Sign in with Claude' })
  ).toBeNull();
  expect(screen.getByText(/Signed in with Claude/)).toBeTruthy();
  second.unmount();

  render(() => (
    <MacroComputers
      harnesses={[{ ...harness, claude_mode: 'macro_credits' }]}
      buying={false}
      onBuyingChange={() => {}}
    />
  ));
  expect(
    screen.queryByRole('button', { name: 'Sign in with Claude' })
  ).toBeNull();
  expect(screen.queryByRole('button', { name: 'Finish setup' })).toBeNull();
  expect(screen.getByText(/Claude: Macro credits/)).toBeTruthy();
});

it('tells a trialing team computers are for paid plans and links to Billing', async () => {
  mocks.offersError = new ThrownResultError([
    {
      code: 'TEAM_ON_TRIAL',
      message:
        'Computers are available on paid plans. Your team is on a trial.',
    },
  ]);
  render(() => <Machines />);

  expect(
    await screen.findByText(
      'Computers can be added once your trial ends and your team is on a paid plan.'
    )
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Get a computer' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Go to Billing' }));
  expect(mocks.openSettings).toHaveBeenCalledWith('Billing');
});

it('tells a team with no paid plan to subscribe, on the row and in the dialog', async () => {
  // What the client makes of a 422 from /team/computers/purchase-offers.
  mocks.offersError = new ThrownResultError([
    { code: 'NO_PAID_PLAN', message: 'the team has no active subscription' },
  ]);
  render(() => <Machines />);

  expect(
    await screen.findByText(
      'Computers need a paid Macro plan. Your team does not have one yet.'
    )
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Get a computer' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Go to Billing' }));
  expect(mocks.openSettings).toHaveBeenCalledWith('Billing');
});

it('shows the sizes loading as a skeleton, never a bare spinner', async () => {
  mocks.offersPending = true;
  render(() => <Machines />);

  fireEvent.click(screen.getByRole('button', { name: 'Get a computer' }));
  expect(
    await screen.findByRole('status', { name: 'Loading computer sizes' })
  ).toBeTruthy();
  expect(screen.queryByText('Loading...')).toBeNull();
  expect(screen.getByRole('button', { name: 'Buy' })).toHaveProperty(
    'disabled',
    true
  );
});

it('says computers are unavailable when sizes fail with a 503, and retries on Retry', async () => {
  // What the client makes of a 503 from /team/computers/purchase-offers.
  mocks.offersError = new ThrownResultError([
    {
      code: 'COMPUTERS_UNAVAILABLE',
      message: 'computers are not available',
    },
  ]);
  render(() => <Machines />);

  fireEvent.click(screen.getByRole('button', { name: 'Get a computer' }));
  expect((await screen.findByRole('alert')).textContent).toBe(
    "Computers aren't available right now. Try again later."
  );
  expect(screen.getByRole('button', { name: 'Close' })).toBeTruthy();
  expect(screen.queryByRole('radio')).toBeNull();

  fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  expect(mocks.refetchOffers).toHaveBeenCalledOnce();
});

it('offers an account outside the rollout nothing but Close', async () => {
  mocks.offersError = new ThrownResultError([
    { code: 'ROLLOUT_DISABLED', message: 'not enabled' },
  ]);
  render(() => <Machines />);

  fireEvent.click(screen.getByRole('button', { name: 'Get a computer' }));
  expect((await screen.findByRole('alert')).textContent).toBe(
    "Computers aren't available for this account yet."
  );
  expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Go to Billing' })).toBeNull();
  expect(screen.getByRole('button', { name: 'Close' })).toBeTruthy();
});

it("reopens a computer's setup at Bring your AI when a notification asks", async () => {
  mocks.computers = [
    {
      id: 'computer-1',
      name: 'Build machine',
      size: 'standard',
      vcpus: 4,
      memoryGib: 8,
      diskGib: 100,
      catalogEntry: 'standard@2026-11',
      status: 'ready',
      poweredOn: true,
      agentCount: 1,
      purchasedBy: 'viewer',
      createdAt: '2026-01-01T00:00:00Z',
      harnessId: 'harness-build',
      setupCompletedAt: null,
    },
  ];
  render(() => <Machines />);
  expect(screen.queryByTestId('setup-step')).toBeNull();

  requestComputerSetup('computer-1');

  expect((await screen.findByTestId('setup-step')).textContent).toBe(
    'computer-1:claude'
  );
  expect(computerSetupRequest()).toBeUndefined();
});

it('puts Get a Macro computer on top with its facts, or as one row when compact', () => {
  const first = render(() => <Machines />);
  expect(
    screen.getByText('Get a Macro computer', { selector: 'h2' })
  ).toBeTruthy();
  expect(
    screen.getByText("A hosted computer where your team's agents run.")
  ).toBeTruthy();
  expect(
    screen.getAllByRole('listitem').map((item) => item.textContent)
  ).toEqual([
    'Always on, never sleeps',
    'Runs on your Claude plan or Macro credits',
    'Included with your plan',
  ]);
  first.unmount();

  render(() => <GetComputerEntry variant="compact" onGet={() => {}} />);
  expect(
    screen.queryByText('Get a Macro computer', { selector: 'h2' })
  ).toBeNull();
  expect(screen.getByText('Hosted, always on')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Get a computer' })).toBeTruthy();
});
